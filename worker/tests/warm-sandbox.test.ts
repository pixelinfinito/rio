import { afterEach, expect, it, vi } from "vitest";
import {
  SandboxRunner,
  WARM_IDLE_MS,
  type WarmSearchRequest,
} from "../src/sandbox";
import { MemorySnapshot, StoredSnapshot } from "../src/snapshot";
import type { Execution, Env } from "../src/types";

const search: WarmSearchRequest = {
  review_id: "review",
  snapshot_id: "a".repeat(64),
  version: "head",
  pattern: "needle",
  scope: "src",
  scoped: true,
};
const job: Execution = {
  protocol: 1,
  review_id: search.review_id,
  snapshot_id: search.snapshot_id,
  version: "head",
  needs: ["head"],
  network: false,
  job_id: "job",
  kind: "run",
  attempt: 1,
  command: ["true"],
  limits: { wall_ms: 1000, memory_mb: 1024, cpu: 1, output_bytes: 65536 },
};

function fixture() {
  vi.useFakeTimers();
  const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
  const files = { "src/a": { content: "needle", mode: 0o100644 } };
  const tree = { paths: 1, bytes: 6 };
  const open = vi.spyOn(StoredSnapshot, "open").mockResolvedValue({
    ...new MemorySnapshot({ base: files, head: files }),
    index: { trees: { head: tree, base: tree } },
    links: async () => ({}),
  } as unknown as StoredSnapshot);
  const first = vi.fn(async () => ({ object_key: "key", status: "leased" }));
  const env = {
    DB: { prepare: () => ({ bind: () => ({ first }) }) },
  } as unknown as Env;
  const calls: string[] = [];
  const ready = Promise.withResolvers<void>();
  const container = {
    running: false,
    slow: true,
    miss: false,
    start() {
      this.running = true;
    },
    async destroy() {
      this.running = false;
    },
    async exec(args: string[], options: { signal: AbortSignal }) {
      const name = args.at(-1)!;
      calls.push(name);
      const slow = name === "hydrate" && this.slow;
      const result =
        name === "hydrate"
          ? { hydrated: true, extract_ms: 12 }
          : this.miss
            ? { outcome: "cache_miss" }
            : name === "search-cached"
              ? { outcome: "ok", results: [] }
              : {
                  job_id: "job",
                  attempt: 1,
                  version: "head",
                  exit_code: 0,
                  stdout: "",
                  stderr: "",
                  timed_out: false,
                  truncated: false,
                };
      return {
        stdin: new WritableStream({
          close() {
            if (slow) ready.resolve();
          },
        }),
        output: async () => {
          if (slow)
            await new Promise((_, reject) => {
              options.signal.addEventListener("abort", () =>
                reject(new Error("aborted")),
              );
            });
          return {
            exitCode: 0,
            stdout: new TextEncoder().encode(JSON.stringify(result)),
          };
        },
      };
    },
  };
  const runner = new SandboxRunner({ container } as any, env);
  return { runner, container, ready: ready.promise, calls, open, first, warn };
}

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

it("shares one cold transfer and falls back across searches until a later retry succeeds", async () => {
  const { runner, container, ready, calls, open, first, warn } = fixture();
  const searches = Promise.all(
    Array.from({ length: 20 }, (_, i) =>
      runner.searchWarm({ ...search, pattern: String(i) }),
    ),
  );
  await ready;
  await runner.onIdleAlarm();
  expect(container.running).toBe(true);
  expect(await runner.searchWarm({ ...search, version: "base" })).toEqual({
    outcome: "unavailable",
  });
  await vi.advanceTimersByTimeAsync(61000);
  expect(await searches).toEqual(
    Array(20).fill({ outcome: "unavailable", reason: "transfer_timeout" }),
  );
  expect(warn).toHaveBeenCalledOnce();
  expect(await runner.searchWarm(search)).toEqual({ outcome: "unavailable" });
  expect(calls).toEqual(["hydrate"]);
  expect(open).toHaveBeenCalledOnce();
  expect(first).toHaveBeenCalledOnce();
  container.slow = false;
  await vi.advanceTimersByTimeAsync(WARM_IDLE_MS);
  expect(await runner.searchWarm(search)).toMatchObject({ outcome: "ok" });
  expect(calls).toEqual(["hydrate", "hydrate", "search-cached"]);
  await runner.onIdleAlarm();
  expect(container.running).toBe(false);
});

it("gives a late run the shared transfer timing and lets its retry recover immediately", async () => {
  const { runner, container, ready, calls } = fixture();
  const pending = runner.searchWarm(search);
  await ready;
  await vi.advanceTimersByTimeAsync(60000);
  const result = runner.runWarm(job);
  await vi.advanceTimersByTimeAsync(1000);
  expect(await pending).toMatchObject({ outcome: "unavailable" });
  const failure = await result;
  expect(failure).toMatchObject({
    phase: "transfer",
    timed_out: true,
    timing: { transfer_ms: 61000 },
  });
  expect(failure.timing!.archive_bytes).toBeGreaterThan(0);
  container.slow = false;
  expect(await runner.runWarm(job)).toMatchObject({ exit_code: 0 });
  expect(await runner.searchWarm(search)).toMatchObject({ outcome: "ok" });
  expect(calls).toEqual(["hydrate", "hydrate", "run-cached", "search-cached"]);
});

it("reports a timeout during a cache-miss refill as a transfer failure", async () => {
  const { runner, container, ready, calls } = fixture();
  container.slow = false;
  await runner.searchWarm(search);
  container.slow = container.miss = true;
  const result = runner.runWarm(job);
  await ready;
  await vi.advanceTimersByTimeAsync(61000);
  expect(await result).toMatchObject({ phase: "transfer", timed_out: true });
  expect(calls).toEqual(["hydrate", "search-cached", "run-cached", "hydrate"]);
});

it("stops all waiting searches without reporting a transfer timeout", async () => {
  const { runner, container, ready, warn } = fixture();
  const pending = Promise.all([
    runner.searchWarm(search),
    runner.searchWarm(search),
  ]);
  await ready;
  await runner.stop();
  expect(await pending).toEqual([
    { outcome: "stopped" },
    { outcome: "stopped" },
  ]);
  expect(container.running).toBe(false);
  expect(warn).not.toHaveBeenCalled();
});
