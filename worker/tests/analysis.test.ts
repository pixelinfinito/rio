import { expect, it, vi } from "vitest";
import { analyseChange } from "../src/analysis";
import { applicability, changeContext, traceInputs } from "../src/catalogs";
import { inventory, touchedKinds } from "../src/contracts";
import {
  BATCH_BYTES,
  LARGE,
  MemorySnapshot,
  visitChanges,
} from "../src/snapshot";
import type { ChangedFile, File, Graph } from "../src/types";

const file = (content: string): File => ({ mode: 0o100644, content });
const empty: Graph = { nodes: [], edges: [] };
const graphs = { base: empty, head: empty };
const options = { graphs, hops: 2, sensitivePaths: [], catalogName: null };

it("reviews a 273-file incremental change beyond the whole-change limit, keeping only a batch of pairs", async () => {
  // Generate bytes lazily so the fixture itself never holds both trees.
  const changed = Array.from({ length: 273 }, (_, i) => ({
    path: `file-${i}.json`,
  }));
  const size = 128 * 1024;
  const tree = MemorySnapshot.tree({});
  let bytes = 0,
    largest = 0,
    scans = 0;
  const snapshot = (head: boolean) => ({
    ...tree,
    async *list() {
      for (const { path } of [...changed].sort((a, b) =>
        a.path.localeCompare(b.path),
      ))
        yield { path, mode: 0o100644, size, pack: "", offset: 0, hash: "" };
    },
    async many(entries: { path: string }[]) {
      bytes += entries.length * size;
      if (head) largest = Math.max(largest, entries.length * size * 2);
      return entries.map(({ path }) => {
        const out = new Uint8Array(size).fill(32);
        if (head && path === "file-272.json")
          out.set(new TextEncoder().encode("CREATE TABLE final_table(id int)"));
        return out;
      });
    },
    async *batches() {
      scans++;
    },
  });
  const result = await analyseChange({
    ...options,
    changed,
    snapshot: { base: snapshot(false), head: snapshot(true) },
  });
  expect(bytes).toBe(273 * 2 * size);
  expect(largest).toBeLessThanOrEqual(BATCH_BYTES);
  expect(result.omitted.files).toBe(0);
  expect(result.inventory.map((e) => e.name)).toEqual(["final_table"]);
  expect(scans).toBe(1);
});

it("keeps global declaration order and catalog signals across batches without a security consumer scan", async () => {
  const changed: ChangedFile[] = [
    { path: "z.ts" },
    { path: "padding.json" },
    { path: "a.ts", old_path: "old.ts" },
  ];
  const before = { "old.ts": "export const old = 1;" };
  const after = {
    "z.ts": Array.from(
      { length: 220 },
      (_, i) => `export const n${i} = req.body;`,
    ).join("\n"),
    "padding.json": " ".repeat(BATCH_BYTES),
    "a.ts": "app.get('/late', handler);\nconst value = req.body;\n",
  };
  const snapshot = new MemorySnapshot({
    base: { "old.ts": file(before["old.ts"]) },
    head: Object.fromEntries(
      Object.entries(after).map(([p, t]) => [p, file(t)]),
    ),
  });
  const contents = { base: before, head: after };
  const entries = await inventory({
    contents,
    changed,
    graphs,
    hops: 2,
    read: async () => null,
  });
  const context = changeContext({
    contents,
    changed,
    frameworks: [],
    node_kinds: touchedKinds(entries, changed, contents),
    sensitive_paths: [],
  });
  const name = "owasp-top10-2025";
  const items = applicability(name, context).applicable;
  const scan = vi.spyOn(snapshot.head, "batches");
  const result = await analyseChange({
    ...options,
    snapshot,
    changed,
    catalogName: name,
  });
  expect(scan).not.toHaveBeenCalled();
  expect(result.context).toEqual(context);
  expect(result.trace).toEqual(traceInputs(items, changed, contents, graphs));
  expect(result.inventory).toEqual([]);
  const contracts = await analyseChange({ ...options, snapshot, changed });
  expect(scan).toHaveBeenCalledOnce();
  expect(contracts.inventory.map((e) => e.name)).toEqual(
    entries.map((e) => e.name),
  );
  expect(contracts.inventory).toHaveLength(100);
  expect(contracts.inventory[0].name).toBe("GET /late");
});

it("skips both sides of oversized pairs and never treats a rename as an addition", async () => {
  const snapshot = new MemorySnapshot({
    base: { "old.ts": file("old") },
    head: { "new.ts": file("new") },
  });
  const stat = snapshot.base.stat;
  snapshot.base.stat = async (path) => ({
    ...(await stat(path)!),
    size: LARGE + 1,
  });
  const read = vi.spyOn(snapshot.head, "many");
  const visit = vi.fn();
  expect(
    await visitChanges(
      snapshot,
      [{ path: "new.ts", old_path: "old.ts" }],
      visit,
    ),
  ).toEqual({ files: 1, bytes: LARGE + 4 });
  expect(visit).not.toHaveBeenCalled();
  expect(read).not.toHaveBeenCalled();
});

it("looks up very large path lists incrementally and also bounds empty-file batches", async () => {
  const tree = MemorySnapshot.tree({});
  const list = vi.spyOn(tree, "list");
  const changed = Array.from({ length: 9000 }, (_, i) => ({ path: String(i) }));
  const seen: string[] = [];
  const omitted = await visitChanges(
    { base: tree, head: tree },
    changed,
    async (files) => {
      expect(files.length).toBeLessThanOrEqual(1024);
      seen.push(...files.map((f) => f.path));
    },
  );
  expect(omitted).toEqual({ files: 0, bytes: 0 });
  expect(list).not.toHaveBeenCalled();
  expect(seen).toEqual(changed.map((f) => f.path));
});
