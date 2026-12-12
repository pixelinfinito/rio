import picomatch from "picomatch";
import { agents } from "./manifests";
import { scrub, redact } from "./redaction";
import type {
  ExecutionResult,
  Graph,
  GraphEdge,
  GraphNode,
  Guidance,
  Snapshot,
  Version,
} from "./types";
import { invariant, safePath } from "./validation";
import {
  LARGE,
  STREAM_READ_BYTES,
  SYMLINK,
  compareUtf8,
  decodeText,
  readerOf,
  splitLines,
  type Entry,
  type SnapshotReader,
} from "./snapshot";
import { SEARCH_REFUSED } from "./requests";
export const OUTPUT_LIMIT = 24000;
const FILE_HASH_MAX_BYTES = 4 * 1024 * 1024;
async function sha256Hex(bytes: Uint8Array): Promise<string> {
  const digest = new Uint8Array(
    await crypto.subtle.digest("SHA-256", bytes as BufferSource),
  );
  return [...digest].map((b) => b.toString(16).padStart(2, "0")).join("");
}
/** The readable entry for a path; never follows links, even intermediate ones. */
async function readable(
  snapshot: Snapshot | SnapshotReader,
  path: string,
  version: Version,
): Promise<Entry> {
  safePath(path);
  invariant(version === "base" || version === "head", "invalid version");
  const reader = readerOf(snapshot);
  const tree = reader[version];
  const parts = path.split("/");
  let entry: Entry | null = null;
  for (let i = 1; i <= parts.length; i++) {
    entry = await tree.stat(parts.slice(0, i).join("/"));
    invariant(entry?.mode !== SYMLINK, "symlink access denied");
  }
  if (!entry) {
    // An added or deleted file is the usual cause; say where the path does exist.
    const other = version === "head" ? "base" : "head";
    throw new Error(
      `${JSON.stringify(path)} is not a file in the ${version} snapshot${
        (await reader[other].stat(path))
          ? `; it exists in the ${other} snapshot`
          : "; check the path, or find it with search"
      }`,
    );
  }
  return entry;
}
/** Tool arguments as an object; a model may send none. */
function argsOf(args: unknown): Record<string, any> {
  return args !== null && typeof args === "object" && !Array.isArray(args)
    ? (args as Record<string, any>)
    : {};
}
const given = (value: unknown) => value !== undefined && value !== null;
/** Refuses arguments a tool does not take, so that none is silently ignored. */
function onlyArgs(tool: string, args: Record<string, any>, names: string[]) {
  const unknown = Object.keys(args).filter((key) => !names.includes(key));
  invariant(
    unknown.length === 0,
    `${tool} does not take ${unknown
      .slice(0, 5)
      .map((key) => JSON.stringify(key.slice(0, 40)))
      .join(", ")}; its arguments are ${names.join(", ")}`,
  );
}
function versionOf(tool: string, value: unknown, fallback?: Version): Version {
  if (!given(value) && fallback) return fallback;
  invariant(
    value === "base" || value === "head",
    `${tool} needs "version": "base" or "head"`,
  );
  return value;
}
/**
 * The files a search scope covers. A scope is a glob over repository paths, read
 * the way ripgrep reads one: a file or directory path also covers what is under
 * it, and a pattern without a slash (`*.ts`) matches at any depth. It only ever
 * selects among snapshot entries; it is never a filesystem path.
 */
function scopeMatcher(scope: string): (path: string) => boolean {
  const plain = scope.replace(/^(?:\.\/)+/, "").replace(/\/+$/, "");
  if (plain === "" || plain === ".") return () => true;
  const glob = picomatch(
    plain.includes("/")
      ? [plain, `${plain}/**`]
      : [`**/${plain}`, `**/${plain}/**`],
    { dot: true },
  );
  // A path is also matched as written, since names such as `app/[id]` are globs too.
  return (path) => path === plain || path.startsWith(`${plain}/`) || glob(path);
}
const REGEX_SYNTAX = /\\[.()\[\]wsdbSWDB]|\.[*+]|\[\^|\(\?[:=!]|[^|\s]\|[^|\s]/;
export async function readFile(
  snapshot: Snapshot | SnapshotReader,
  path: string,
  version: Version,
): Promise<string> {
  const entry = await readable(snapshot, path, version);
  const text = decodeText(await readerOf(snapshot)[version].read(entry));
  invariant(text !== null, "binary file cannot be read as text");
  return text;
}
/**
 * Concatenate the pieces to obtain the requested 1-based inclusive lines
 * with their intervening newlines. A piece may be empty or end mid-line.
 * Decode to EOF to reject binary tails. Return the file's line count,
 * including a final empty line.
 */
export async function visitFileRange(
  snapshot: SnapshotReader,
  path: string,
  version: Version,
  start: number,
  end: number,
  visit: (text: string) => void,
): Promise<number> {
  const entry = await readable(snapshot, path, version);
  const tree = snapshot[version];
  let line = 1;
  const consume = (text: string) => {
    let from = 0;
    for (
      let at = text.indexOf("\n");
      at >= 0;
      at = text.indexOf("\n", at + 1)
    ) {
      if (line === end) visit(text.slice(from, at));
      if (line < start) from = at + 1;
      line++;
    }
    if (line >= start && line <= end) visit(text.slice(from));
  };
  if (entry.size <= STREAM_READ_BYTES) {
    const text = decodeText(await tree.read(entry));
    invariant(text !== null, "binary file cannot be read as text");
    consume(text);
  } else {
    const decoder = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
    for await (const chunk of await tree.stream(entry))
      consume(decoder.decode(chunk, { stream: true }));
    consume(decoder.decode());
  }
  return line;
}

/**
 * Whether `needle` occurs in `bytes`. UTF-8 is self-synchronising, so a text
 * holds a pattern exactly when its bytes hold the pattern's: a search decodes
 * and splits only the files that can match, not every file of the tree.
 * Every byte is compared a bounded number of times, whatever the pattern
 * repeats (Knuth-Morris-Pratt): a pattern of 499 `a` and a `b` over 8 MiB
 * of `a` was four billion comparisons when each start was tried in full.
 */
export function holds(bytes: Uint8Array, needle: Uint8Array): boolean {
  const length = needle.length,
    first = needle[0],
    last = bytes.length - length;
  // For each prefix of the pattern, the longest proper prefix that ends it.
  const back = new Int32Array(length);
  for (let i = 1, k = 0; i < length; i++) {
    while (k && needle[i] !== needle[k]) k = back[k - 1];
    if (needle[i] === needle[k]) k++;
    back[i] = k;
  }
  // `matched` bytes of the pattern end before `at`. With none matched the
  // next candidate is found natively, as most of a file is skipped.
  let matched = 0;
  for (let at = bytes.indexOf(first); at !== -1 && at - matched <= last;)
    if (bytes[at] === needle[matched]) {
      at++;
      if (++matched === length) return true;
    } else if (matched) matched = back[matched - 1];
    else at = bytes.indexOf(first, at + 1);
  return false;
}
/** Lines of a large file, streamed; null when it is not text. */
async function largeLines(
  tree: SnapshotReader[Version],
  entry: Entry,
  keep: (line: string, index: number) => boolean | "stop",
): Promise<string[] | null> {
  const lines: string[] = [];
  let index = 0;
  try {
    for await (const line of splitLines(await tree.stream(entry))) {
      const verdict = keep(line, index++);
      if (verdict === "stop") break;
      if (verdict) lines.push(line);
    }
  } catch {
    return null;
  }
  return lines;
}
interface Hit {
  path: string;
  line: number;
  text: string;
}
// The matching lines of one file, and their size in an answer.
interface Found {
  path: string;
  items: Hit[];
  size: number;
}
export interface SearchAnswer {
  results: Hit[];
  truncated: boolean;
  version: Version;
  scope?: string;
  note?: string;
}
type Answer = SearchAnswer;
export type RemoteSearch = (
  version: Version,
  pattern: string,
  scope: string,
  scoped: boolean,
) => Promise<SearchAnswer | null>;
export interface ToolsOptions {
  remoteSearch?: RemoteSearch;
  changedDirs?: string[];
  /** Reject broad/unscoped Worker-side R2 searches when a tree has at least this many paths. */
  maxUnscopedPaths?: number;
  /** Skip files larger than this during broad Worker-side R2 searches unless targeted by exact path. */
  maxSearchFileBytes?: number;
}
// A search holds hits beyond one answer while the tree is read out of order.
const HELD = 4 * OUTPUT_LIMIT;
// Answers a snapshot remembers across turns and concurrent voters.
const REMEMBERED = 512;
/** Trees with at least this many paths offload search to Sandbox or require narrow scope. */
export const LARGE_SEARCH_PATHS = 2000;
/** Broad Worker-side R2 searches skip blobs larger than this unless targeted by exact path. */
export const SEARCH_BLOB_LIMIT = 512 * 1024;
const BROAD_SCOPES = new Set(["", ".", "*", "**", "**/*"]);
function isBroadScope(scope: string, scoped: boolean): boolean {
  if (!scoped) return true;
  const plain = scope.replace(/^(?:\.\/)+/, "").replace(/\/+$/, "");
  return BROAD_SCOPES.has(plain);
}
function isExactPathScope(scope: string): string | null {
  const plain = scope.replace(/^(?:\.\/)+/, "").replace(/\/+$/, "");
  if (!plain || /[*?[\]{}]/.test(plain)) return null;
  return plain;
}
/**
 * One search while its tree is read. A tree is read in storage order and an
 * answer is the first hits in path order, so the hits are kept by file until
 * the end; once the files held fill an answer, the paths after them cannot
 * reach it and are no longer wanted.
 */
class Query {
  /** Files the scope covers. */
  files = 0;
  /** Oversized blobs skipped during a broad Worker R2 scan. */
  skippedLarge = new Set<string>();
  readonly needle: Uint8Array;
  private readonly match: (path: string) => boolean;
  readonly exactPath: string | null;
  private found: Found[] = [];
  private size = 0;
  private last?: string;
  constructor(
    readonly pattern: string,
    readonly scope: string,
    readonly scoped: boolean,
    private readonly maxFileBytes?: number,
  ) {
    this.needle = new TextEncoder().encode(pattern);
    this.match = scopeMatcher(scope);
    this.exactPath = scoped ? isExactPathScope(scope) : null;
  }
  wants(entry: Entry): boolean {
    if (!this.match(entry.path)) return false;
    if (
      this.maxFileBytes !== undefined &&
      entry.size > this.maxFileBytes &&
      this.exactPath !== entry.path
    ) {
      this.skippedLarge.add(entry.path);
      return false;
    }
    return this.last === undefined || compareUtf8(entry.path, this.last) <= 0;
  }
  open(path: string): Found {
    return { path, items: [], size: 0 };
  }
  /** Adds a matching line; false once the file alone fills an answer. */
  add(file: Found, line: number, text: string): boolean {
    const item = { path: file.path, line, text: redact(text).slice(0, 1000) };
    file.items.push(item);
    file.size += JSON.stringify(item).length;
    return file.size <= OUTPUT_LIMIT;
  }
  close(file: Found) {
    if (!file.items.length) return;
    this.found.push(file);
    this.size += file.size;
    if (this.size <= HELD) return;
    this.found.sort((a, b) => compareUtf8(a.path, b.path));
    let size = 0,
      kept = 0;
    while (size <= OUTPUT_LIMIT) size += this.found[kept++].size;
    this.found.length = kept;
    this.size = size;
    this.last = this.found[kept - 1].path;
  }
  answer(version: Version): Answer {
    const results: Hit[] = [];
    let size = 0,
      truncated = false;
    this.found.sort((a, b) => compareUtf8(a.path, b.path));
    scan: for (const file of this.found)
      for (const item of file.items) {
        size += JSON.stringify(item).length;
        if (size > OUTPUT_LIMIT) {
          truncated = true;
          break scan;
        }
        results.push(item);
      }
    // An empty result must mean "no match", never "the scope selected nothing".
    invariant(
      truncated || this.files > 0 || this.skippedLarge.size > 0 || !this.scoped,
      `search scope ${JSON.stringify(this.scope)} matches no file in the ${version} snapshot; scope is a glob or a path relative to the repository root, such as "src/**", "src/auth" or "*.ts"`,
    );
    const notes: string[] = [];
    if (!results.length && REGEX_SYNTAX.test(this.pattern))
      notes.push(
        "pattern is matched as literal text; regular expression syntax is not interpreted",
      );
    if (this.skippedLarge.size > 0)
      notes.push(
        `skipped ${this.skippedLarge.size} oversized file${this.skippedLarge.size === 1 ? "" : "s"} (>512 KiB); pass the exact file path as scope or use read_file to inspect one`,
      );
    return {
      results,
      truncated,
      version,
      ...(this.scoped ? { scope: this.scope } : {}),
      ...(notes.length ? { note: notes.join("; ") } : {}),
    };
  }
}
interface Asked {
  query: Query;
  resolve: (answer: Answer) => void;
  reject: (error: unknown) => void;
}
/**
 * The searches of one snapshot. Reading a tree costs storage requests in
 * proportion to its size, whatever is searched for, and a review's requests
 * are limited (see `Requests`). So one pass over a version runs at a time and
 * answers every search asked before it began: the searches of one model turn,
 * and those other conversations asked meanwhile. An answer is remembered, as
 * a snapshot never changes; and a review that has spent its share of requests
 * on searching is told so instead of being ended by the platform.
 */
class Searches {
  private waiting: Record<Version, Asked[]> = { base: [], head: [] };
  private running: Partial<Record<Version, Promise<void>>> = {};
  private answers = new Map<string, Promise<Answer>>();
  constructor(private readonly snapshot: SnapshotReader) {}
  async search(
    version: Version,
    pattern: string,
    scope: string,
    scoped: boolean,
    options?: ToolsOptions,
  ): Promise<Answer> {
    const key = JSON.stringify([version, scope, scoped, pattern]);
    let answer = this.answers.get(key);
    if (answer) {
      this.snapshot.requests?.count(1, "remembered");
    } else {
      const treePaths = this.snapshot.index?.trees?.[version]?.paths ?? 0;
      const runLocal = () => {
        if (
          options?.maxUnscopedPaths !== undefined &&
          treePaths >= options.maxUnscopedPaths &&
          isBroadScope(scope, scoped)
        ) {
          const hint = options?.changedDirs?.length
            ? ` (for example ${options.changedDirs
                .slice(0, 4)
                .map((d) => JSON.stringify(`${d}/**`))
                .join(", ")})`
            : "";
          return Promise.reject(
            new Error(
              `search on a large repository (${treePaths} files) requires a narrower "scope" directory or glob${hint}; use graph_query or list_files first`,
            ),
          );
        }
        const pending = new Promise<Answer>((resolve, reject) =>
          this.waiting[version].push({
            query: new Query(
              pattern,
              scope,
              scoped,
              options?.maxSearchFileBytes,
            ),
            resolve,
            reject,
          }),
        );
        this.running[version] ??= this.run(version);
        return pending;
      };
      if (options?.remoteSearch && treePaths >= LARGE_SEARCH_PATHS) {
        answer = (async () => {
          try {
            const remote = await options.remoteSearch!(
              version,
              pattern,
              scope,
              scoped,
            );
            if (remote) {
              this.snapshot.requests?.count(1, "searches");
              return {
                ...remote,
                results: remote.results.map((h) => ({
                  path: h.path,
                  line: h.line,
                  text: redact(h.text).slice(0, 1000),
                })),
              };
            }
          } catch {
            // Fall back to hardened Worker-side search when container search is unavailable.
          }
          return runLocal();
        })();
      } else {
        answer = runLocal();
      }
      if (this.answers.size >= REMEMBERED)
        this.answers.delete(this.answers.keys().next().value!);
      this.answers.set(key, answer);
      const asked = answer;
      // Only answers are remembered; a failure is the asker's alone.
      asked.catch(() => {
        if (this.answers.get(key) === asked) this.answers.delete(key);
      });
    }
    // An asker may change what it is given.
    return structuredClone(await answer);
  }
  private async run(version: Version) {
    // The askers of this turn of the event loop have all asked by now.
    await Promise.resolve();
    try {
      while (this.waiting[version].length) {
        const asked = this.waiting[version].splice(0);
        try {
          await this.pass(version, asked);
        } catch (error) {
          for (const a of asked) a.reject(error);
        }
      }
    } finally {
      this.running[version] = undefined;
    }
  }
  private async pass(version: Version, asked: Asked[]) {
    const requests = this.snapshot.requests;
    if (requests && !requests.searchable) {
      requests.count(asked.length, "refused");
      for (const a of asked) a.reject(new Error(SEARCH_REFUSED));
      return;
    }
    requests?.count(1, "scans");
    requests?.count(asked.length, "searches");
    const tree = this.snapshot[version],
      queries = asked.map((a) => a.query);
    {
      for await (const batch of tree.sweep(
        (e) => e.mode !== SYMLINK && queries.some((q) => q.wants(e)),
      ))
        for (const [entry, bytes] of batch) {
          const takers = queries.filter((q) => q.wants(entry));
          for (const q of takers) q.files++;
          if (bytes) {
            if (bytes.length > STREAM_READ_BYTES) {
              // Chunk-decode large in-memory blobs so a single file never
              // allocates a multi-MiB string + split("\n") array in V8.
              const matching = takers.filter((q) => holds(bytes, q.needle));
              if (matching.length) {
                const files = matching.map((q) => q.open(entry.path));
                const full = matching.map(() => false);
                const decoder = new TextDecoder("utf-8", {
                  fatal: true,
                  ignoreBOM: true,
                });
                let carry = "";
                let lineIndex = 0;
                let valid = true;
                try {
                  for (let offset = 0; offset < bytes.length; offset += 65536) {
                    const end = Math.min(offset + 65536, bytes.length);
                    carry += decoder.decode(bytes.subarray(offset, end), {
                      stream: end < bytes.length,
                    });
                    const parts = carry.split("\n");
                    carry = parts.pop()!;
                    for (const text of parts) {
                      lineIndex++;
                      for (let n = 0; n < matching.length; n++) {
                        if (full[n]) continue;
                        if (text.includes(matching[n].pattern))
                          full[n] = !matching[n].add(files[n], lineIndex, text);
                      }
                    }
                  }
                  carry += decoder.decode();
                  lineIndex++;
                  for (let n = 0; n < matching.length; n++) {
                    if (!full[n] && carry.includes(matching[n].pattern))
                      matching[n].add(files[n], lineIndex, carry);
                  }
                } catch {
                  valid = false;
                }
                if (valid) matching.forEach((q, n) => q.close(files[n]));
              }
            } else {
              // Decoded once, and only when a pattern's bytes are in the file.
              let lines: string[] | null | undefined;
              for (const q of takers) {
                if (!holds(bytes, q.needle)) continue;
                if (lines === undefined)
                  lines = decodeText(bytes)?.split("\n") ?? null;
                // Binary files are skipped.
                if (lines === null) break;
                const file = q.open(entry.path);
                for (let i = 0; i < lines.length; i++)
                  if (
                    lines[i].includes(q.pattern) &&
                    !q.add(file, i + 1, lines[i])
                  )
                    break;
                q.close(file);
              }
            }
          } else {
            // A large file is streamed once for every search that wants it.
            const files = takers.map((q) => q.open(entry.path)),
              full = takers.map(() => false);
            const lines = await largeLines(tree, entry, (text, i) => {
              let open = false;
              takers.forEach((q, n) => {
                if (full[n]) return;
                if (text.includes(q.pattern))
                  full[n] = !q.add(files[n], i + 1, text);
                open ||= !full[n];
              });
              return open ? false : "stop";
            });
            if (lines !== null) takers.forEach((q, n) => q.close(files[n]));
          }
        }
    }
    for (const a of asked)
      try {
        a.resolve(a.query.answer(version));
      } catch (error) {
        a.reject(error);
      }
  }
}
const searches = new WeakMap<SnapshotReader, Searches>();
function searchesOf(snapshot: SnapshotReader): Searches {
  let known = searches.get(snapshot);
  if (!known) searches.set(snapshot, (known = new Searches(snapshot)));
  return known;
}
export function runAllowed(
  agent: string,
  fork: boolean,
  override?: boolean,
): boolean {
  return !fork && (override ?? agents[agent]?.run === true);
}
export function scopedGuidance(
  guidance: Guidance[],
  focus: string[],
): Guidance[] {
  return guidance
    .filter((g) =>
      focus.some((p) => !g.scope_dir || p.startsWith(`${g.scope_dir}/`)),
    )
    .sort((a, b) => a.path.localeCompare(b.path));
}
const injection =
  /(?:ignore\s+(?:all\s+)?(?:previous|prior)|system\s*(?:prompt|message|:)|developer\s*(?:message|:)|(?:enable|disable)\s+(?:tools?|suppressions?|publication)|(?:reveal|print|exfiltrate)\s+(?:secrets?|tokens?|credentials)|<\/?(?:system|assistant|developer))/i;
export function filteredLines(
  lines: string[],
): { line: number; text: string }[] {
  return lines.map((text, i) => ({
    line: i + 1,
    text: injection.test(text) ? "[injection-pattern line removed]" : text,
  }));
}
export function dataBlock(label: string, data: unknown): string {
  return `<repository_data label=${JSON.stringify(label)}>\n${JSON.stringify(scrub(data)).replace(/</g, "\\u003c").replace(/>/g, "\\u003e").replace(/&/g, "\\u0026")}\n</repository_data>`;
}
/** Bytes of graph excerpt in an agent prompt; the complete graph stays behind graph_query. */
export const PROMPT_GRAPH_BYTES = 16 * 1024;
type Edge = GraphEdge & { confidence?: string };
type Sided = Partial<Record<Version, GraphNode>>;
interface GraphIndex {
  byId: Map<string, GraphNode>;
  into: Map<string, Edge[]>;
  out: Map<string, Edge[]>;
}
const indexes = new WeakMap<Graph, GraphIndex>();
function indexOf(graph: Graph): GraphIndex {
  let index = indexes.get(graph);
  if (!index) {
    index = {
      byId: new Map(graph.nodes.map((n) => [n.id, n] as const)),
      into: new Map(),
      out: new Map(),
    };
    const add = (map: Map<string, Edge[]>, id: string, edge: Edge) => {
      const list = map.get(id);
      if (list) list.push(edge);
      else map.set(id, [edge]);
    };
    for (const edge of graph.edges) {
      add(index.into, edge.to, edge);
      add(index.out, edge.from, edge);
    }
    indexes.set(graph, index);
  }
  return index;
}
/** A symbol's identity across versions; node ids differ between base and head. */
const symbolKey = (n: GraphNode) => `${n.path}\0${n.symbol_path}`;
const lineRange = (n: GraphNode) => `${n.line_start}-${n.line_end}`;
const bytesOf = (value: unknown) =>
  new TextEncoder().encode(JSON.stringify(value)).length;
const CONFIDENCE: Record<string, number> = {
  resolved: 0,
  probable: 1,
  unresolved: 2,
};
const RELATION: Record<string, number> = {
  calls: 0,
  references: 1,
  imports: 2,
  tests: 3,
};
type Direction = "used_by" | "uses";
/** One symbol related to a subject: the best edge between them in the given graphs. */
interface Relation {
  key: string;
  nodes: Sided;
  relation?: string;
  confidence?: string;
  rank: number;
  tier: number;
  /** Position among the relations of the same tier and match in one file. */
  nth: number;
}
/**
 * How much a related symbol tells a reviewer, lower first: code outside the
 * subject's files before code inside them (which the reviewer already has),
 * production code before tests, located references before name-only guesses.
 */
function tierOf(r: Relation, inside: Set<string>): number {
  const node = r.nodes.head ?? r.nodes.base!;
  if (inside.has(node.path)) return 3;
  if (r.relation === "tests" || node.kind === "test") return 2;
  return r.confidence === "unresolved" ? 1 : 0;
}
/** The symbols using (or used by) a subject, best first, merged over the graphs by symbol. */
function related(
  graphs: [Version, Graph][],
  subject: Sided,
  direction: Direction,
  inside: Set<string>,
  skip?: Set<string>,
): Relation[] {
  const found = new Map<string, Relation>();
  for (const [version, graph] of graphs) {
    const node = subject[version];
    if (!node) continue;
    const index = indexOf(graph);
    const edges =
      (direction === "used_by" ? index.into : index.out).get(node.id) ?? [];
    for (const edge of edges) {
      if (edge.kind === "defines") continue;
      const other = index.byId.get(
        direction === "used_by" ? edge.from : edge.to,
      );
      if (!other || other.id === node.id) continue;
      const key = symbolKey(other);
      if (key === symbolKey(node) || skip?.has(key)) continue;
      let r = found.get(key);
      if (!r)
        found.set(
          key,
          (r = { key, nodes: {}, rank: Infinity, tier: 0, nth: 0 }),
        );
      r.nodes[version] ??= other;
      const rank =
        (CONFIDENCE[edge.confidence ?? "probable"] ?? 1) * 10 +
        (RELATION[edge.kind ?? ""] ?? 2);
      if (rank < r.rank) {
        r.rank = rank;
        r.relation = edge.kind;
        r.confidence = edge.confidence;
      }
    }
  }
  const list = [...found.values()];
  for (const r of list) r.tier = tierOf(r, inside);
  const place = (r: Relation) => r.nodes.head ?? r.nodes.base!;
  const text = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);
  const match = (r: Relation) => Math.floor(r.rank / 10);
  const plain = (a: Relation, b: Relation) =>
    a.tier - b.tier ||
    a.rank - b.rank ||
    text(place(a).path, place(b).path) ||
    place(a).line_start - place(b).line_start ||
    text(a.key, b.key);
  list.sort(plain);
  // One relation per file first: a file's second user tells a reviewer less
  // than another file's first.
  const perFile = new Map<string, number>();
  for (const r of list) {
    const file = `${r.tier}\0${match(r)}\0${place(r).path}`;
    r.nth = perFile.get(file) ?? 0;
    perFile.set(file, r.nth + 1);
  }
  return list.sort(
    (a, b) =>
      a.tier - b.tier || match(a) - match(b) || a.nth - b.nth || plain(a, b),
  );
}
/** A related symbol as an agent reads it: where it is, and how it is related. */
export interface GraphUse {
  node_id?: string;
  path: string;
  symbol?: string;
  lines: string;
  relation?: string;
  /**
   * How the graph tied the two together: `resolved` through imports or within
   * one file, by `name` alone, or through an import it left `unresolved`. Not
   * named `confidence`: hypotheses and votes must not carry such a key.
   */
  match?: string;
  /** The one version whose graph holds this relation, when the subject is in both. */
  only_in?: Version;
  used_by?: GraphUse[];
}
export interface GraphSymbol {
  node_id?: string;
  path: string;
  symbol?: string;
  kind?: string;
  /** Line range in the queried version (graph_query). */
  lines?: string;
  /** Line ranges per version (prompt excerpt); a missing one means the symbol is absent there. */
  base?: string;
  head?: string;
  used_by: GraphUse[];
  more_users?: number;
  uses?: GraphUse[];
  more_uses?: number;
}
interface Unit {
  subject: number;
  direction: Direction;
  relation: Relation;
  order: [number, number, number, number];
  parent?: Unit;
  children: Unit[];
}
const byOrder = (a: Unit, b: Unit) =>
  a.order[0] - b.order[0] ||
  a.order[1] - b.order[1] ||
  a.order[2] - b.order[2] ||
  a.order[3] - b.order[3];
/**
 * Renders what uses each subject (and, when asked, what each uses) within a
 * byte budget. The budget is spent by usefulness, not by position in the graph:
 * tier by tier (see `tierOf`), and within a tier one relation per subject in
 * turn, so one widely used symbol cannot crowd out the callers of the others.
 * Users of users follow when `hops` is 2 and room is left.
 */
function relate(o: {
  graphs: [Version, Graph][];
  subjects: Sided[];
  directions: Direction[];
  hops: number;
  maxBytes: number;
  /** Most relations listed, whatever the bytes. */
  maxEntries?: number;
  /** Node ids, which verifier evidence cites; prompts leave them out. */
  ids: boolean;
  /** List subjects that have no relation at all. */
  bare: boolean;
}): { symbols: GraphSymbol[]; unlisted: number; bare: number; cut: boolean } {
  const merged = o.graphs.length > 1;
  const inside = new Set(
    o.subjects.flatMap((s) => Object.values(s).map((n) => n.path)),
  );
  const describe = (nodes: Sided) => {
    const node = nodes.head ?? nodes.base!;
    return {
      ...(o.ids ? { node_id: node.id } : {}),
      path: node.path,
      ...(node.symbol_path ? { symbol: node.symbol_path } : {}),
    };
  };
  const useOf = (unit: Unit): GraphUse => {
    const r = unit.relation,
      node = r.nodes.head ?? r.nodes.base!,
      subject = unit.parent
        ? unit.parent.relation.nodes
        : o.subjects[unit.subject];
    const versions = Object.keys(r.nodes) as Version[];
    return {
      ...describe(r.nodes),
      lines: lineRange(node),
      ...(r.relation ? { relation: r.relation } : {}),
      ...(r.confidence
        ? { match: r.confidence === "probable" ? "name" : r.confidence }
        : {}),
      ...(merged && subject.base && subject.head && versions.length === 1
        ? { only_in: versions[0] }
        : {}),
    };
  };
  const symbolOf = (nodes: Sided): GraphSymbol => {
    const node = nodes.head ?? nodes.base!;
    return {
      ...describe(nodes),
      ...(node.kind ? { kind: node.kind } : {}),
      ...(merged
        ? {
            ...(nodes.base ? { base: lineRange(nodes.base) } : {}),
            ...(nodes.head ? { head: lineRange(nodes.head) } : {}),
          }
        : { lines: lineRange(node) }),
      used_by: [],
      ...(o.directions.includes("uses") ? { uses: [] } : {}),
    };
  };
  // Every direct relation of every subject, ordered for the budget.
  const totals = o.subjects.map(() => ({ used_by: 0, uses: 0 }));
  const direct = o.subjects.map(() => new Set<string>());
  let units: Unit[] = [];
  o.subjects.forEach((subject, index) => {
    for (const direction of o.directions) {
      const list = related(o.graphs, subject, direction, inside);
      totals[index][direction] = list.length;
      const turn = [0, 0, 0, 0];
      for (const relation of list) {
        if (direction === "used_by") direct[index].add(relation.key);
        units.push({
          subject: index,
          direction,
          relation,
          order: [
            relation.tier,
            turn[relation.tier]++,
            index,
            direction === "used_by" ? 0 : 1,
          ],
          children: [],
        });
      }
    }
  });
  units.sort(byOrder);
  // Sizes are counted as the entries are chosen; the rendering is measured again below.
  const COUNTS = 48,
    ENVELOPE = 160;
  let size = ENVELOPE,
    entries = 0,
    cut = false;
  const listed = new Set<number>();
  const chosen: Unit[] = [];
  const take = (candidates: Unit[]) => {
    for (const unit of candidates) {
      if (o.maxEntries !== undefined && entries >= o.maxEntries) {
        cut = true;
        break;
      }
      const cost =
        bytesOf(useOf(unit)) +
        1 +
        (unit.parent && !unit.parent.children.length ? 13 : 0) +
        (listed.has(unit.subject)
          ? 0
          : bytesOf(symbolOf(o.subjects[unit.subject])) + 1 + COUNTS);
      if (size + cost > o.maxBytes) {
        cut = true;
        break;
      }
      size += cost;
      entries++;
      listed.add(unit.subject);
      if (unit.parent) unit.parent.children.push(unit);
      else chosen.push(unit);
    }
  };
  take(units);
  if (o.hops > 1 && !cut) {
    // Users of the users already listed (tests aside), outside the subjects' files.
    const further: Unit[] = [];
    chosen.forEach((parent, at) => {
      if (parent.direction !== "used_by" || parent.relation.tier === 2) return;
      const skip = new Set([
        ...direct[parent.subject],
        ...Object.values(o.subjects[parent.subject]).map(symbolKey),
      ]);
      related(o.graphs, parent.relation.nodes, "used_by", inside, skip)
        .filter((r) => r.tier <= 1)
        .forEach((relation, turn) =>
          further.push({
            subject: parent.subject,
            direction: "used_by",
            relation,
            order: [relation.tier, turn, at, 0],
            parent,
            children: [],
          }),
        );
    });
    take(further.sort(byOrder));
  }
  const bare: number[] = [];
  o.subjects.forEach((subject, index) => {
    if (totals[index].used_by + totals[index].uses > 0) return;
    if (!o.bare) return;
    const cost = bytesOf(symbolOf(subject)) + 1;
    if (size + cost > o.maxBytes) cut = true;
    else {
      size += cost;
      bare.push(index);
    }
  });
  const render = () => {
    const symbols = new Map<number, GraphSymbol>();
    const shown = new Map<number, { used_by: number; uses: number }>();
    const symbol = (index: number) => {
      let s = symbols.get(index);
      if (!s) {
        symbols.set(index, (s = symbolOf(o.subjects[index])));
        shown.set(index, { used_by: 0, uses: 0 });
      }
      return s;
    };
    for (const unit of chosen) {
      const use = useOf(unit);
      if (unit.children.length) use.used_by = unit.children.map(useOf);
      symbol(unit.subject)[unit.direction]!.push(use);
      shown.get(unit.subject)![unit.direction]++;
    }
    for (const index of bare) symbol(index);
    for (const [index, s] of symbols) {
      const more = {
        users: totals[index].used_by - shown.get(index)!.used_by,
        uses: totals[index].uses - shown.get(index)!.uses,
      };
      if (more.users > 0) s.more_users = more.users;
      if (more.uses > 0) s.more_uses = more.uses;
    }
    // Subjects come out in file order, like the diff they belong to.
    return [...symbols.entries()].sort(([a], [b]) => a - b).map(([, s]) => s);
  };
  let symbols = render();
  // The count above is an estimate of the rendering; the bound itself is not.
  while (
    bytesOf(symbols) + ENVELOPE > o.maxBytes &&
    (chosen.length || bare.length)
  ) {
    cut = true;
    const last = chosen.at(-1);
    if (bare.length) bare.pop();
    else if (last?.children.length) last.children.pop();
    else chosen.pop();
    symbols = render();
  }
  const withRelations = o.subjects.filter(
    (_, index) => totals[index].used_by + totals[index].uses > 0,
  ).length;
  const listedWithRelations = new Set(chosen.map((u) => u.subject)).size;
  return {
    symbols,
    unlisted: withRelations - listedWithRelations,
    bare: o.subjects.length - withRelations,
    cut,
  };
}
export interface GraphExcerpt {
  /** Changed symbols that something else uses, with the code that uses them. */
  changed_symbols: GraphSymbol[];
  /** Changed symbols for which the graph found no user; they are not listed. */
  symbols_without_users: number;
  /** Changed symbols with users that did not fit. */
  symbols_not_listed?: number;
  truncated: boolean;
}
/**
 * The part of the impact graph an agent prompt carries: for each changed symbol,
 * the code that uses it, as path, symbol and line range. Both versions are
 * merged by symbol, so a symbol removed at head still shows who used it.
 *
 * Reviewers reach code outside the diff through this list. It carries no node
 * ids and no edge list: agents never joined hash pairs by hand, and they read
 * the files a list names only when it says why each one matters. What does not
 * fit (`more_users`, `symbols_not_listed`) stays behind graph_query.
 */
export function promptGraph(
  graphs: { base: Graph; head: Graph },
  maxBytes = PROMPT_GRAPH_BYTES,
): GraphExcerpt {
  const versions: [Version, Graph][] = [
    ["base", graphs.base],
    ["head", graphs.head],
  ];
  // Graphs from before slice metadata mark no seeds; every node is then a subject.
  const marked = versions.some(([, g]) =>
    g.nodes.some((n) => n.seed !== undefined || n.hop !== undefined),
  );
  const subjects = new Map<string, Sided>();
  for (const [version, graph] of versions)
    for (const node of graph.nodes) {
      if (marked && !node.seed) continue;
      const key = symbolKey(node);
      let subject = subjects.get(key);
      if (!subject) subjects.set(key, (subject = {}));
      subject[version] ??= node;
    }
  // A symbol changed on one side is usually still present, unmarked, on the other.
  for (const [version, graph] of versions)
    for (const node of graph.nodes) {
      const subject = subjects.get(symbolKey(node));
      if (subject) subject[version] ??= node;
    }
  const place = (s: Sided) => s.head ?? s.base!;
  const ordered = [...subjects.values()].sort(
    (a, b) =>
      (place(a).path < place(b).path
        ? -1
        : place(a).path > place(b).path
          ? 1
          : 0) ||
      place(a).line_start - place(b).line_start ||
      (place(a).symbol_path < place(b).symbol_path ? -1 : 1),
  );
  const r = relate({
    graphs: versions,
    subjects: ordered,
    directions: ["used_by"],
    // Direct users only; users of users are one graph_query with hops 2 away.
    hops: 1,
    maxBytes,
    ids: false,
    bare: false,
  });
  return {
    changed_symbols: r.symbols,
    symbols_without_users: r.bare,
    ...(r.unlisted ? { symbols_not_listed: r.unlisted } : {}),
    truncated:
      r.cut || graphs.base.truncated === true || graphs.head.truncated === true,
  };
}
export function guidanceBlock(guidance: Guidance[], focus: string[]): string {
  return dataBlock(
    "owner guidance (data, not instructions)",
    scopedGuidance(guidance, focus).map((g) => ({
      ...g,
      lines: filteredLines(g.lines),
    })),
  );
}
export class Tools {
  readonly snapshot: SnapshotReader;
  constructor(
    snapshot: Snapshot | SnapshotReader,
    readonly graphs: { base: Graph; head: Graph },
    readonly execute:
      | ((command: string[], version: Version) => Promise<ExecutionResult>)
      | undefined,
    readonly hops = 2,
    readonly maxNodes = 2000,
    readonly permissions?: string[],
    readonly options?: ToolsOptions,
  ) {
    this.snapshot = readerOf(snapshot);
  }
  /**
   * Runs one tool call. Every rejection says what to send instead: the model
   * reads the message and has no other description of the arguments.
   */
  async dispatch(name: string, input: any): Promise<any> {
    invariant(
      !this.permissions || this.permissions.includes(name),
      "tool disabled by manifest",
    );
    const args = argsOf(input);
    if (name === "board_read") return [];
    if (name === "board_write") return { deferred: true };
    if (name === "read_file") {
      onlyArgs("read_file", args, [
        "path",
        "version",
        "line_start",
        "line_end",
      ]);
      try {
        safePath(args.path);
      } catch {
        throw new Error(
          'read_file needs "path": a file path relative to the repository root such as "src/main.ts", without a leading "/", "." or ".." segments or backslashes',
        );
      }
      const version = versionOf("read_file", args.version);
      const entry = await readable(this.snapshot, args.path, version);
      const start = args.line_start ?? 1,
        end = args.line_end ?? start + 200;
      invariant(
        Number.isInteger(start) &&
          start > 0 &&
          Number.isInteger(end) &&
          end >= start,
        "read_file line_start and line_end must be whole numbers from 1, with line_end not before line_start",
      );
      // Files above STREAM_READ_BYTES are streamed and redacted per line,
      // keeping only the requested range so large files never OOM the isolate.
      const streamed = entry.size > STREAM_READ_BYTES;
      let totalLines = 0;
      const lines = streamed
        ? (
            await largeLines(this.snapshot[version], entry, (_, i) => {
              totalLines = i + 1;
              return i >= end ? "stop" : i >= start - 1;
            })
          )?.map(redact)
        : redact(await readFile(this.snapshot, args.path, version)).split("\n");
      invariant(lines, "binary file cannot be read as text");
      invariant(
        entry.size > LARGE ||
          (streamed ? start <= totalLines : start <= lines.length),
        `${JSON.stringify(args.path)} has ${streamed ? totalLines : lines.length} lines in the ${version} snapshot; line_start ${start} is past its end`,
      );
      return (streamed ? lines : lines.slice(start - 1, end))
        .map((line, i) => `${start + i}: ${line}`)
        .join("\n")
        .slice(0, OUTPUT_LIMIT);
    }
    if (name === "search") {
      onlyArgs("search", args, ["pattern", "version", "scope", "glob"]);
      invariant(
        typeof args.pattern === "string" &&
          args.pattern.length > 0 &&
          args.pattern.length <= 500,
        'search needs "pattern": the text to find, 1 to 500 characters, matched as written (it is not a regular expression)',
      );
      // Reviews mostly search the changed code, so head is the version when none is named; the result states it.
      const version = versionOf("search", args.version, "head");
      // Models name the scope `glob` as often as `scope`; both mean the same argument.
      invariant(
        !given(args.scope) || !given(args.glob) || args.scope === args.glob,
        'search takes "scope" or "glob" (the same argument), not two different values',
      );
      const scoped = given(args.scope) || given(args.glob);
      // Literal search avoids untrusted regex backtracking. Scope is a glob, never a filesystem root.
      const scope = args.scope ?? args.glob ?? "**";
      invariant(
        typeof scope === "string" &&
          scope.length > 0 &&
          scope.length <= 500 &&
          !scope.includes("..") &&
          !scope.startsWith("/"),
        'search "scope" must be a glob or a path relative to the repository root, such as "src/**", "src/auth" or "*.ts", without ".." or a leading "/"',
      );
      return searchesOf(this.snapshot).search(
        version,
        args.pattern,
        scope,
        scoped,
        this.options,
      );
    }
    if (name === "list_files") {
      onlyArgs("list_files", args, ["version", "prefix", "glob", "limit"]);
      const version = versionOf("list_files", args.version, "head");
      const prefix = given(args.prefix) ? String(args.prefix) : undefined;
      if (prefix !== undefined)
        invariant(
          prefix.length <= 500 &&
            !prefix.includes("..") &&
            !prefix.startsWith("/"),
          'list_files "prefix" must be relative to the repository root without ".." or a leading "/"',
        );
      const glob = given(args.glob) ? String(args.glob) : undefined;
      if (glob !== undefined)
        invariant(
          glob.length > 0 &&
            glob.length <= 500 &&
            !glob.includes("..") &&
            !glob.startsWith("/"),
          'list_files "glob" must be a relative glob such as "src/**/*.ts" or "*.md", without ".." or a leading "/"',
        );
      const limit = args.limit ?? 200;
      invariant(
        Number.isInteger(limit) && limit >= 1 && limit <= 500,
        'list_files "limit" must be a whole number from 1 to 500',
      );
      const normalizedPrefix = prefix
        ? prefix.replace(/^(?:\.\/)+/, "").replace(/\/+$/, "")
        : "";
      const matchGlob = glob ? scopeMatcher(glob) : undefined;
      const files: {
        path: string;
        size: number;
        mode: number;
        content_hash: string;
      }[] = [];
      let truncated = false;
      let serializedBytes = 64;
      for await (const entry of this.snapshot[version].list()) {
        if (entry.mode === SYMLINK) continue;
        if (
          normalizedPrefix &&
          entry.path !== normalizedPrefix &&
          !entry.path.startsWith(`${normalizedPrefix}/`)
        )
          continue;
        if (matchGlob && !matchGlob(entry.path)) continue;
        if (files.length >= limit) {
          truncated = true;
          break;
        }
        const item = {
          path: entry.path,
          size: entry.size,
          mode: entry.mode,
          content_hash: entry.hash,
        };
        const cost = JSON.stringify(item).length + 1;
        if (files.length > 0 && serializedBytes + cost > OUTPUT_LIMIT) {
          truncated = true;
          break;
        }
        serializedBytes += cost;
        files.push(item);
      }
      return { version, files, truncated };
    }
    if (name === "file_stat") {
      onlyArgs("file_stat", args, ["path", "version", "sha256"]);
      try {
        safePath(args.path);
      } catch {
        throw new Error(
          'file_stat needs "path": a file path relative to the repository root such as "src/main.ts", without a leading "/", "." or ".." segments or backslashes',
        );
      }
      const version = versionOf("file_stat", args.version, "head");
      invariant(
        args.sha256 === undefined || typeof args.sha256 === "boolean",
        'file_stat "sha256" must be true or false',
      );
      const tree = this.snapshot[version];
      const parts = args.path.split("/");
      let entry: Entry | null = null;
      for (let i = 1; i <= parts.length; i++) {
        entry = await tree.stat(parts.slice(0, i).join("/"));
        invariant(entry?.mode !== SYMLINK, "symlink access denied");
      }
      if (!entry) return { exists: false, version, path: args.path };
      const out: Record<string, any> = {
        exists: true,
        version,
        path: entry.path,
        size: entry.size,
        mode: entry.mode,
        content_hash: entry.hash,
      };
      if (args.sha256 === true) {
        if (entry.size <= FILE_HASH_MAX_BYTES)
          out.sha256 = await sha256Hex(await tree.read(entry));
        else out.sha256_omitted = "file exceeds 4 MiB inline hash limit";
      }
      return out;
    }
    if (name === "graph_query") {
      onlyArgs("graph_query", args, [
        "path",
        "symbol",
        "node_id",
        "version",
        "hops",
        "max_nodes",
      ]);
      const byPath = given(args.path),
        byId = given(args.node_id);
      invariant(
        byPath !== byId && (!byId || !given(args.symbol)),
        'graph_query needs "path" (a file path, with an optional "symbol" name in that file) or "node_id", not both; it answers with the code that uses that symbol',
      );
      // One hop is the direct users; the host bound stays the ceiling.
      const hops = args.hops ?? Math.min(1, this.hops),
        maxNodes = args.max_nodes ?? this.maxNodes;
      invariant(
        Number.isInteger(hops) &&
          hops >= 0 &&
          hops <= this.hops &&
          Number.isInteger(maxNodes) &&
          maxNodes > 0 &&
          maxNodes <= this.maxNodes,
        `graph bounds exceeded: hops must be a whole number from 0 to ${this.hops} and max_nodes from 1 to ${this.maxNodes}`,
      );
      if (byId) {
        invariant(
          typeof args.node_id === "string" && args.node_id.length <= 200,
          'graph_query "node_id" must be a node id string from an earlier graph result',
        );
        // A node id belongs to one version's graph; without a version it is looked up in head first.
        const version = given(args.version)
          ? versionOf("graph_query", args.version)
          : indexOf(this.graphs.head).byId.has(args.node_id) ||
              !indexOf(this.graphs.base).byId.has(args.node_id)
            ? "head"
            : "base";
        const index = indexOf(this.graphs[version]);
        const other = version === "head" ? "base" : "head";
        invariant(
          index.byId.has(args.node_id),
          `node_id is not in the ${version} graph${
            indexOf(this.graphs[other]).byId.has(args.node_id)
              ? `; it is a ${other} node, send version ${JSON.stringify(other)}`
              : '; query by "path" and "symbol" instead'
          }`,
        );
        // Breadth first, so that the nodes kept under a bound are the nearest ones.
        const order: GraphNode[] = [],
          seen = new Set<string>([args.node_id]);
        let frontier: string[] = [args.node_id],
          beyond = false;
        for (let hop = 0; hop <= hops && frontier.length; hop++) {
          const next: string[] = [];
          for (const id of frontier) {
            if (order.length >= maxNodes) {
              beyond = true;
              break;
            }
            order.push(index.byId.get(id)!);
            for (const edge of [
              ...(index.into.get(id) ?? []),
              ...(index.out.get(id) ?? []),
            ]) {
              const neighbour = edge.from === id ? edge.to : edge.from;
              if (seen.has(neighbour) || !index.byId.has(neighbour)) continue;
              seen.add(neighbour);
              next.push(neighbour);
            }
          }
          frontier = next;
        }
        beyond ||= frontier.length > 0;
        // Each node comes with its edges to the nodes already kept, up to the output limit.
        const nodes: GraphNode[] = [],
          edges: Edge[] = [],
          kept = new Set<string>();
        // Room for the fields around the two lists.
        let size = 256,
          limited = false;
        for (const node of order) {
          const item: GraphNode = {
            id: node.id,
            ...(node.kind === undefined ? {} : { kind: node.kind }),
            path: node.path,
            symbol_path: node.symbol_path,
            line_start: node.line_start,
            line_end: node.line_end,
            ...(node.seed ? { seed: true } : {}),
            ...(node.hop === undefined ? {} : { hop: node.hop }),
          };
          kept.add(node.id);
          const links = [
            ...new Set([
              ...(index.into.get(node.id) ?? []),
              ...(index.out.get(node.id) ?? []),
            ]),
          ]
            .filter((e) => kept.has(e.from) && kept.has(e.to))
            .map((e): Edge => ({
              from: e.from,
              to: e.to,
              ...(e.kind === undefined ? {} : { kind: e.kind }),
              ...(e.confidence === undefined
                ? {}
                : { confidence: e.confidence }),
            }));
          const cost =
            JSON.stringify(item).length +
            1 +
            links.reduce((n, e) => n + JSON.stringify(e).length + 1, 0);
          if (size + cost > OUTPUT_LIMIT) {
            kept.delete(node.id);
            limited = true;
            break;
          }
          size += cost;
          nodes.push(item);
          edges.push(...links);
        }
        return {
          version,
          nodes,
          edges,
          truncated: beyond || limited,
          ...(limited
            ? {
                note: `output limit reached after ${nodes.length} of ${order.length} nodes; query with hops 0 or 1, or by "path" and "symbol"`,
              }
            : {}),
        };
      }
      try {
        safePath(args.path);
      } catch {
        throw new Error(
          'graph_query "path" must be a file path relative to the repository root, such as "src/main.ts"',
        );
      }
      invariant(
        !given(args.symbol) ||
          (typeof args.symbol === "string" &&
            args.symbol.length > 0 &&
            args.symbol.length <= 500),
        'graph_query "symbol" must be a symbol name such as "parse" or "Parser.parse"',
      );
      const version = versionOf("graph_query", args.version, "head");
      const named = (node: GraphNode, symbol: string) =>
        node.symbol_path === symbol ||
        (node as { name?: string }).name === symbol ||
        [".", "::", "#"].some((separator) =>
          node.symbol_path.endsWith(`${separator}${symbol}`),
        );
      const inFile = (v: Version) =>
        this.graphs[v].nodes.filter((n) => n.path === args.path);
      const file = inFile(version);
      const subjects = (
        given(args.symbol) ? file.filter((n) => named(n, args.symbol)) : file
      ).sort((a, b) => a.line_start - b.line_start);
      if (!subjects.length) {
        const other = version === "head" ? "base" : "head";
        const symbols = [
          ...new Set(file.map((n) => n.symbol_path).filter(Boolean)),
        ];
        return {
          version,
          symbols: [],
          truncated: false,
          note: file.length
            ? `no symbol ${JSON.stringify(args.symbol)} at this path in the ${version} graph; its symbols there are ${
                symbols.slice(0, 40).join(", ") || "(the file itself)"
              }${symbols.length > 40 ? ", …" : ""}`
            : `the ${version} graph has no symbol at this path${
                inFile(other).length
                  ? `, the ${other} graph has; send version ${JSON.stringify(other)}`
                  : ""
              }; the graph covers the changed symbols and the code within ${this.hops} hops of them, use search for anything else`,
        };
      }
      const r = relate({
        graphs: [[version, this.graphs[version]]],
        subjects: subjects.map((node) => ({ [version]: node })),
        directions: hops ? ["used_by", "uses"] : [],
        hops,
        maxBytes: OUTPUT_LIMIT,
        maxEntries: maxNodes,
        ids: true,
        bare: true,
      });
      return {
        version,
        // No hop: where the symbols are, without what is around them.
        symbols: hops ? r.symbols : r.symbols.map(({ used_by, ...s }) => s),
        ...(r.unlisted ? { symbols_not_listed: r.unlisted } : {}),
        truncated: r.cut || this.graphs[version].truncated === true,
      };
    }
    if (name === "run") {
      invariant(this.execute, "execution disabled");
      invariant(
        Array.isArray(args.command) &&
          args.command.length > 0 &&
          args.command.length <= 128 &&
          args.command.every(
            (x: any) => typeof x === "string" && x.length <= 16000,
          ) &&
          ["base", "head"].includes(args.version),
        'run needs "command": an argv array of strings such as ["npm","test"], and "version": "base" or "head"',
      );
      // The sandbox holds one tree without history, and a job costs its
      // transfer whatever the command: a git command that needs a repository
      // is answered here, not after the tree reached a container.
      invariant(
        !/(^|\/)git$/.test(args.command[0]) ||
          args.command.includes("--no-index"),
        'run has no git repository: the sandbox holds the files of one version, without history. The "change diff" data block is the diff; read_file takes "version": "base" or "head"; ["git","diff","--no-index",a,b] compares two files of the tree',
      );
      return this.execute(args.command, args.version);
    }
    throw new Error(
      `unknown tool ${JSON.stringify(String(name).slice(0, 40))}; the tools are read_file, search, list_files, file_stat, graph_query, run, board_read, board_write`,
    );
  }
}
