import { expect, it } from "vitest";
import { archiveBatches } from "../src/archive";
import {
  BATCH_BYTES,
  LARGE,
  MemorySnapshot,
  SYMLINK,
  type Entry,
} from "../src/snapshot";

it("groups interleaved packs while bounding prefetched bytes across large files", async () => {
  const entries: Entry[] = [];
  const add = (pack: string, offset: number, size: number, mode = 0o100644) =>
    entries.push({
      path: String(entries.length),
      mode,
      pack,
      offset,
      size,
      hash: "",
    });
  for (let i = 0; i < 8; i++) {
    add("a", (i * BATCH_BYTES) / 8, BATCH_BYTES / 8);
    add("b", (i * BATCH_BYTES) / 8, BATCH_BYTES / 8);
  }
  add("c", 0, LARGE);
  add("c", LARGE, LARGE);
  add("d", 0, LARGE + 1);
  add("e", 0, 0);
  add("f", 0, 5, SYMLINK);
  const reads: string[] = [];
  let outstanding = 0,
    peak = 0;
  const tree = {
    ...MemorySnapshot.tree({}),
    async *list() {
      yield* entries;
    },
    async many(batch: Entry[]) {
      reads.push(...new Set(batch.map((e) => e.pack)));
      return batch.map((e) => {
        if (e.size > LARGE) return null;
        outstanding += e.size;
        peak = Math.max(peak, outstanding);
        return new Uint8Array([Number(e.path)]);
      });
    },
  };
  const seen: Entry[] = [];
  for await (const batch of archiveBatches(tree)) {
    for (const [entry, bytes] of batch) {
      if (entry.size > LARGE) expect(bytes).toBeNull();
      else {
        expect(bytes![0]).toBe(Number(entry.path));
        outstanding -= entry.size;
      }
      seen.push(entry);
    }
  }
  expect(peak).toBe(LARGE);
  expect(outstanding).toBe(0);
  expect(seen).toEqual(
    entries
      .filter((e) => e.mode !== SYMLINK)
      .sort((a, b) => a.pack.localeCompare(b.pack)),
  );
  expect(reads).toEqual(["a", "b", "c", "c", "d", "e"]);
});
