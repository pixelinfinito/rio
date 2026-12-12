import {
  consumersOf,
  HITS_PER_NAME,
  declarations,
  frameworks,
  manifestPaths,
  taintMap,
  touchedKinds,
  type ContractEntry,
  type TaintHit,
} from "./contracts";
import {
  SINKS,
  applicability,
  catalog,
  changeContext,
  traceInputs,
} from "./catalogs";
import {
  decodeText,
  LARGE,
  SYMLINK,
  visitChanges,
  type SnapshotReader,
  type TreeReader,
} from "./snapshot";
import type { ChangedFile, Graph, Version } from "./types";

/** Every text file of a tree once, in path order, for textual consumers. */
async function* textFiles(tree: TreeReader): AsyncGenerator<[string, string]> {
  for await (const batch of tree.batches(
    (e) =>
      e.mode !== SYMLINK && /\.(?:[cm]?[jt]sx?|py|rs|sql|sh)$/.test(e.path),
  ))
    for (const [entry, bytes] of batch) {
      const text = bytes ? decodeText(bytes) : null;
      if (text !== null) yield [entry.path, text];
    }
}

export interface AnalysisInput {
  changed: ChangedFile[];
  snapshot: SnapshotReader;
  graphs: Record<Version, Graph>;
  hops: number;
  catalogName: string | null;
  sensitivePaths: string[];
}

/**
 * Retain only the first declarations in inventory order and the first hits in
 * change order. In particular, scanning for consumers must never overlap the
 * lifetime of the change's text, or run for the security catalog.
 */
export async function analyseChange(input: AnalysisInput, pathsOnly = false) {
  const { changed, snapshot, graphs, hops, catalogName } = input;
  const read = async (version: Version, path: string) => {
    const tree = snapshot[version];
    const entry = await tree.stat(path);
    if (!entry || entry.mode === SYMLINK) return null;
    if (entry.size > LARGE) throw new Error("analysis dependency too large");
    return decodeText(await tree.read(entry));
  };
  const empty = { base: {}, head: {} };
  let entries: ContractEntry[] = [];
  const kinds = catalogName ? touchedKinds([], changed, empty) : undefined;
  const hits = new Map<string, TaintHit[]>();
  if (catalogName) {
    for (const name of SINKS) hits.set(name, []);
    for (const item of catalog(catalogName).items)
      for (const name of [...item.trace.sources, ...item.trace.sinks])
        hits.set(name, []);
  }
  const omitted = pathsOnly
    ? { files: 0, bytes: 0 }
    : await visitChanges(snapshot, changed, async (files, contents) => {
        await declarations({ changed: files, contents, read }, entries, kinds);
        // Slices of names and excerpts can retain a multi-MiB source string.
        entries = structuredClone(entries);
        if (!catalogName) return;
        const needed = [...hits.keys()].filter(
          (name) => hits.get(name)!.length < HITS_PER_NAME,
        );
        for (const hit of taintMap(needed, files, contents)) {
          const list = hits.get(hit.name)!;
          if (list.length < HITS_PER_NAME) list.push(structuredClone(hit));
        }
      });
  if (!catalogName) {
    if (!pathsOnly)
      await consumersOf(entries, {
        changed,
        graphs,
        hops,
        scan: (version) => textFiles(snapshot[version]),
      });
    return {
      inventory: entries,
      context: null,
      trace: null,
      omitted,
      failed: pathsOnly,
    };
  }
  for (const entry of entries) kinds!.add(entry.kind);
  const detected = new Set(frameworks([], changed));
  if (!pathsOnly)
    for (const path of manifestPaths(changed)) {
      const text = (await read("head", path)) ?? (await read("base", path));
      if (text !== null)
        for (const label of frameworks([[path, text]], [])) detected.add(label);
    }
  const taint = [...hits.keys()].sort().flatMap((name) => hits.get(name)!);
  const context = changeContext({
    changed,
    contents: empty,
    frameworks: [...detected].sort(),
    node_kinds: kinds!,
    sensitive_paths: input.sensitivePaths,
    taint,
  });
  const items = applicability(catalogName, context).applicable;
  return {
    inventory: [],
    context,
    trace: traceInputs(items, changed, empty, graphs, taint),
    omitted,
    failed: pathsOnly,
  };
}
