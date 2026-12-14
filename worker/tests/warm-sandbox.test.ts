import {
  env as testEnv,
  evictDurableObject,
  runInDurableObject,
} from "cloudflare:test";
import { afterEach, expect, it, vi } from "vitest";
import {
  SandboxRunner,
  WarmSession,
  WARM_IDLE_MS,
  type WarmSearchRequest,
} from "../src/sandbox";
import {
  smallWarmReview,
  smallWarmCommand,
  smallWarmArgv,
} from "../src/warm-routing";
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
const reader = [
  "python3",
  "-c",
  "import json; print(json.load(open('data.json')))",
];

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
  const commands: string[][] = [];
  const ready = Promise.withResolvers<void>();
  const container = {
    images: { runner: "pinned-image" },
    exitCode: 0,
    tainted: false,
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
      if (name === "hydrate") this.miss = false;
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
                  exit_code: this.exitCode,
                  cache_tainted: this.tainted,
                  stdout: "",
                  stderr: "",
                  timed_out: false,
                  truncated: false,
                };
      return {
        stdin: new WritableStream({
          write(chunk) {
            if (name === "run-cached")
              commands.push(
                JSON.parse(new TextDecoder().decode(chunk)).command,
              );
          },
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
  return {
    runner,
    env,
    container,
    ready: ready.promise,
    calls,
    commands,
    open,
    first,
    warn,
  };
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

it("gates both sealed trees, the binding and a stable slice of new review IDs", () => {
  const tree = { bytes: 448 * 1024 ** 2, paths: 30000 };
  const trees = { base: tree, head: tree };
  const env = {
    RUNNER_BACKEND: "sandbox",
    WARM_SANDBOX_PERCENT: "25",
    WARM_SANDBOX: {},
  } as Env;
  const id = "3fffffff-0000-4000-8000-000000000000";
  expect(smallWarmReview(env, id, trees)).toBe(true);
  expect(
    smallWarmReview(env, "40000000-0000-4000-8000-000000000000", trees),
  ).toBe(false);
  for (const WARM_SANDBOX_PERCENT of [
    undefined,
    "0",
    "-1",
    "NaN",
    "1.5",
    "101",
  ]) {
    expect(smallWarmReview({ ...env, WARM_SANDBOX_PERCENT }, id, trees)).toBe(
      false,
    );
  }
  expect(smallWarmReview({ ...env, WARM_SANDBOX: undefined }, id, trees)).toBe(
    false,
  );
  expect(
    smallWarmReview({ ...env, RUNNER_BACKEND: "self-hosted" }, id, trees),
  ).toBe(false);
  for (const version of ["base", "head"]) {
    for (const bad of [
      undefined,
      { ...tree, bytes: -1 },
      { ...tree, paths: 30001 },
      { ...tree, bytes: tree.bytes + 1 },
    ])
      expect(smallWarmReview(env, id, { ...trees, [version]: bad })).toBe(
        false,
      );
  }
  for (const cmd of [
    "sh",
    "cargo",
    "./cat",
    "script/wc",
    "python3",
    "node",
    "/tmp/bin/cat",
  ])
    expect(smallWarmCommand([cmd])).toBe(false);
});

function tier() {
  const f = fixture();
  f.container.slow = false;
  const start = vi.spyOn(f.container, "start");
  const saved = new Map();
  const ctx = {
    container: f.container,
    storage: {
      kv: {
        get: (k: string) => saved.get(k),
        put: (k: string, v: string) => saved.set(k, v),
        delete: (k: string) => saved.delete(k),
      },
    },
  } as unknown as DurableObjectState;
  const legacy = vi.fn(async (_url: string, _options: RequestInit) =>
    Response.json({ legacy: true }),
  );
  f.env.SANDBOX = {
    idFromName: (name: string) => name,
    get: (name: string) => {
      expect(name).toBe("warm-review");
      return { fetch: legacy };
    },
  } as any;
  let object = new WarmSession(ctx, f.env);
  const request = async (path: string, body?: unknown) =>
    (
      await object.fetch(
        new Request("https://sandbox/" + path, {
          method: "POST",
          body: JSON.stringify(body),
        }),
      )
    ).json();
  return {
    ...f,
    start,
    legacy,
    saved,
    ctx,
    request,
    evict: () => {
      object = new WarmSession(ctx, f.env);
    },
  };
}

it("recovers both tree hints after eviction on either tier without fetching the snapshot again", async () => {
  for (const small of [false, true]) {
    const { ctx, env, open, calls, saved, container } = tier();
    const attach = () => {
      const runner = new SandboxRunner(ctx, env, small);
      if (!small) runner.enableWarmRecovery();
      return runner;
    };
    await attach().searchWarm(search);
    await attach().searchWarm({ ...search, version: "base" });
    const result = await attach().runWarm(job);
    expect(result.timing?.archive_bytes).toBe(0);
    await attach().searchWarm({ ...search, version: "base" });
    expect(open).toHaveBeenCalledTimes(2);
    expect(calls).toEqual([
      "hydrate",
      "search-cached",
      "hydrate",
      "search-cached",
      "run-cached",
      "search-cached",
    ]);
    expect(saved.size).toBe(2);
    await attach().onIdleAlarm();
    expect(saved.size).toBe(0);
    expect(container.running).toBe(false);
    await attach().searchWarm(search);
    expect(open).toHaveBeenCalledTimes(3);
    await attach().stop();
    expect(saved.size).toBe(0);
    vi.restoreAllMocks();
  }
});

it("keeps normal full-size reviews outside the recovery experiment", async () => {
  const { ctx, env, saved, open } = tier();
  await new SandboxRunner(ctx, env).searchWarm(search);
  expect(saved.size).toBe(0);
  await new SandboxRunner(ctx, env).searchWarm(search);
  expect(open).toHaveBeenCalledTimes(2);
});

it("recovers from SQLite across an actual Durable Object eviction", async () => {
  const { env, container, open } = tier();
  vi.useRealTimers();
  const ns = (testEnv as { TEST_WARM_SANDBOX: DurableObjectNamespace })
    .TEST_WARM_SANDBOX;
  const sandbox = ns.get(ns.idFromName("warm-recovery"));
  const read = () =>
    runInDurableObject(sandbox, (_, { storage }) =>
      new SandboxRunner(
        { container: container as any, storage },
        env,
        true,
      ).searchWarm(search),
    );
  expect(await read()).toMatchObject({ outcome: "ok" });
  await evictDurableObject(sandbox);
  expect(await read()).toMatchObject({ outcome: "ok" });
  expect(open).toHaveBeenCalledOnce();
});

it("never trusts an old hint for another snapshot, review or replacement container", async () => {
  const { request, evict, calls, container } = tier();
  await request("search-warm", search);
  evict();
  const changed = { ...search, snapshot_id: "b".repeat(64) };
  await request("search-warm", changed);
  evict();
  const other = { ...changed, review_id: "different" };
  await request("search-warm", other);
  container.running = false;
  evict();
  await request("search-warm", other);
  expect(calls.filter((x) => x === "hydrate")).toHaveLength(4);
});

it("coalesces stale disk misses after eviction and refills before executing a command", async () => {
  const { request, evict, calls, container, open, legacy } = tier();
  await request("search-warm", search);
  evict();
  container.miss = true;
  const results = await Promise.all([
    request("search-warm", search),
    request("search-warm", search),
  ]);
  expect(results.every((r) => r.outcome === "ok")).toBe(true);
  expect(open).toHaveBeenCalledTimes(2);
  evict();
  container.miss = true;
  expect(await request("execute-warm", job)).toMatchObject({ exit_code: 0 });
  expect(calls.slice(-3)).toEqual(["run-cached", "hydrate", "run-cached"]);
  expect(open).toHaveBeenCalledTimes(3);
  expect(legacy).not.toHaveBeenCalled();
});

it("preserves a newer refill when an earlier cache miss arrives late", async () => {
  const { request, container, open, evict } = tier();
  await request("search-warm", search);
  evict();
  container.miss = true;
  const { started, finish } = delayNextOutput(container);
  const delayed = request("search-warm", search);
  await started.promise;
  expect(await request("execute-warm", job)).toMatchObject({ exit_code: 0 });
  finish.resolve();
  expect(await delayed).toMatchObject({ outcome: "ok" });
  evict();
  await request("search-warm", search);
  expect(open).toHaveBeenCalledTimes(2);
});

it("drops a tainted hint even on a nonzero exit without repeating the job", async () => {
  const { request, container, calls, saved, evict } = tier();
  container.tainted = true;
  container.exitCode = 1;
  expect(await request("execute-warm", job)).toMatchObject({ exit_code: 1 });
  expect(saved.size).toBe(0);
  evict();
  await request("search-warm", search);
  expect(calls).toEqual(["hydrate", "run-cached", "hydrate", "search-cached"]);
});

it("keeps command results and stops the container when hint deletion fails", async () => {
  const { ctx, request, container, warn, calls } = tier();
  await request("search-warm", search);
  vi.spyOn(ctx.storage.kv, "delete").mockImplementation(() => {
    throw new Error("unavailable");
  });
  container.tainted = true;
  expect(await request("execute-warm", job)).toMatchObject({ exit_code: 0 });
  expect(warn).toHaveBeenCalledWith("warm sandbox cache hints unavailable");
  expect(calls).toEqual(["hydrate", "search-cached", "run-cached"]);
  await request("stop");
  expect(container.running).toBe(false);
});

it("sizes only short inline data inspections for bounded Python", () => {
  expect(smallWarmCommand(reader)).toBe(true);
  expect(
    smallWarmCommand([
      "/usr/bin/python3",
      "-c",
      "import tomllib, pathlib; print(tomllib.loads(pathlib.Path('settings.toml').read_text()))",
    ]),
  ).toBe(true);
  for (const cmd of [
    ["python3", "-m", "unittest", "tests"],
    ["python3", "script.py"],
    ["python3", "-c", "import json; print(json.loads('[]'))"],
    ["python3", "-c", "import pandas; " + reader[2]],
    ["python3", "-c", reader[2] + "\nimport numpy"],
    [
      "python3",
      "-c",
      "import json, subprocess; subprocess.run(json.load(open('cmd')))",
    ],
    ["python3", "-c", reader[2].padEnd(2049)],
    ["./python3", ...reader.slice(1)],
    ["sh", "-c", ...reader],
    [...reader, "extra"],
  ])
    expect(smallWarmCommand(cmd)).toBe(false);
});

it("bounds only small Python executions, without changing the job or retrying exits", async () => {
  const { ctx, env, commands, request, legacy, container, evict, calls } =
    tier();
  const py = {
    ...job,
    command: reader,
    limits: { ...job.limits, memory_mb: 6144 },
  };
  await request("search-warm", search);
  evict();
  container.exitCode = 1;
  expect(await request("execute-warm", py)).toMatchObject({ exit_code: 1 });
  expect(legacy).not.toHaveBeenCalled();
  expect(calls).toEqual(["hydrate", "search-cached", "run-cached"]);
  expect(commands).toEqual([
    [
      "/usr/bin/prlimit",
      "--as=1610612736:1610612736",
      "--nproc=1:1",
      "--",
      ...reader,
    ],
  ]);
  expect(smallWarmArgv(reader)).toEqual(commands[0]);
  expect(smallWarmArgv(["wc", "file"])).toEqual(["wc", "file"]);
  const full = new SandboxRunner(ctx, env);
  await full.runWarm(py);
  expect(commands[1]).toEqual(reader);
  expect(
    await request("execute-warm", {
      ...py,
      limits: { ...py.limits, memory_mb: 12288 },
    }),
  ).toEqual({ legacy: true });
  expect(JSON.parse(legacy.mock.calls[0][1].body as string).command).toEqual(
    reader,
  );
  expect(legacy.mock.calls[0][1].headers).toEqual({ "rio-warm-canary": "1" });
});

it("retains the CPU, disk, network policy and shared versioned hydration at 6 GiB", async () => {
  const { start, request, calls, legacy, container } = tier();
  await request("search-warm", search);
  await request("execute-warm", { ...job, command: ["/usr/bin/wc", "src/a"] });
  await request("search-warm", { ...search, version: "base" });
  expect(start).toHaveBeenCalledExactlyOnceWith({
    image: "pinned-image",
    instance: { vcpu: 4, memoryMib: 6144, diskMb: 20000 },
    enableInternet: false,
    entrypoint: ["/bin/sleep", "1800"],
  });
  expect(calls).toEqual([
    "hydrate",
    "search-cached",
    "run-cached",
    "hydrate",
    "search-cached",
  ]);
  container.exitCode = 137;
  expect(await request("execute-warm", job)).toMatchObject({ exit_code: 137 });
  expect(legacy).not.toHaveBeenCalled();
  expect(await request("stop")).toEqual({ stopped: true });
  expect(container.running).toBe(false);
});

it.each(["start", "exec", "missing image"])(
  "promotes once before dispatch on %s failure and remembers it after eviction",
  async (phase) => {
    const { container, request, start, legacy, evict } = tier();
    if (phase === "start")
      start.mockImplementationOnce(() => {
        throw new Error("no capacity");
      });
    if (phase === "exec")
      vi.spyOn(container, "exec").mockRejectedValueOnce(
        new Error("launch rejected"),
      );
    if (phase === "missing image") container.images.runner = "";
    expect(await request("execute-warm", job)).toEqual({ legacy: true });
    expect(JSON.parse(legacy.mock.calls[0][1].body as string)).toEqual(job);
    evict();
    expect(await request("search-warm", search)).toEqual({ legacy: true });
    expect(legacy).toHaveBeenCalledTimes(2);
    expect(start).toHaveBeenCalledTimes(phase === "missing image" ? 0 : 1);
    expect(container.running).toBe(false);
  },
);

function delayNextOutput(container: ReturnType<typeof fixture>["container"]) {
  const started = Promise.withResolvers<void>();
  const finish = Promise.withResolvers<void>();
  const exec = container.exec.bind(container);
  vi.spyOn(container, "exec").mockImplementationOnce(async (args, options) => {
    const proc = await exec(args, options);
    return {
      ...proc,
      async output() {
        started.resolve();
        await finish.promise;
        return proc.output();
      },
    };
  });
  return { started, finish };
}

it("finishes an active search before retiring the small container on promotion", async () => {
  const { request, container, calls, legacy } = tier();
  await request("search-warm", search);
  const { started, finish } = delayNextOutput(container);
  const pending = request("search-warm", search);
  await started.promise;
  expect(
    await request("execute-warm", { ...job, command: ["cargo", "test"] }),
  ).toEqual({ legacy: true });
  expect(container.running).toBe(true);
  finish.resolve();
  expect(await pending).toEqual({ outcome: "ok", results: [] });
  expect(container.running).toBe(false);
  expect(calls).toEqual(["hydrate", "search-cached", "search-cached"]);
  expect(legacy).toHaveBeenCalledOnce();
  expect(await request("search-warm", search)).toEqual({ legacy: true });
});

it("sends a reader that requests more than 6 GiB directly to the full runner", async () => {
  const { request, start, legacy } = tier();
  const reader = {
    ...job,
    command: ["wc", "src/a"],
    limits: { ...job.limits, memory_mb: 6145 },
  };
  expect(await request("execute-warm", reader)).toEqual({ legacy: true });
  expect(start).not.toHaveBeenCalled();
  expect(legacy).toHaveBeenCalledOnce();
});

it("never replays a transfer timeout during promotion and blocks late requests after stop", async () => {
  const { request, container, ready, legacy, evict } = tier();
  container.slow = true;
  const pending = request("search-warm", search);
  await ready;
  expect(
    await request("execute-warm", { ...job, command: ["cargo", "test"] }),
  ).toEqual({ legacy: true });
  expect(container.running).toBe(true);
  await vi.advanceTimersByTimeAsync(61000);
  expect(await pending).toMatchObject({ reason: "transfer_timeout" });
  expect(container.running).toBe(false);
  await request("stop");
  evict();
  expect(await request("search-warm", search)).toEqual({ outcome: "stopped" });
  expect(await request("execute-warm", job)).toMatchObject({ timed_out: true });
  expect(legacy).toHaveBeenCalledOnce();
});

it("keeps the full-size fallback available if retiring the smaller container fails", async () => {
  const { container, request, legacy, warn } = tier();
  await request("search-warm", search);
  vi.spyOn(container, "destroy").mockRejectedValueOnce(
    new Error("disconnected"),
  );
  expect(
    await request("execute-warm", { ...job, command: ["sh", "-c", "true"] }),
  ).toEqual({ legacy: true });
  expect(warn).toHaveBeenCalledWith("warm sandbox cleanup deferred");
  expect(legacy).toHaveBeenCalledOnce();
  await request("stop");
  expect(container.running).toBe(false);
});

it("propagates uncertain executor failure without resending the command on the other tier", async () => {
  const { container, request, legacy } = tier();
  await request("search-warm", search);
  vi.spyOn(container, "exec").mockRejectedValueOnce(new Error("lost executor"));
  await expect(request("execute-warm", job)).rejects.toThrow("lost executor");
  expect(legacy).not.toHaveBeenCalled();
});

it("keeps the SQLite warm object closed to one-shot jobs and late searches", async () => {
  const ns = (testEnv as { TEST_WARM_SANDBOX: DurableObjectNamespace })
    .TEST_WARM_SANDBOX;
  const sandbox = ns.get(ns.idFromName("warm-review"));
  const post = (path: string, body?: unknown) =>
    sandbox.fetch(`https://sandbox/${path}`, {
      method: "POST",
      body: JSON.stringify(body),
    });
  expect((await post("execute", { ...job, kind: "graph" })).status).toBe(404);
  expect(await (await post("stop")).json()).toEqual({ stopped: true });
  expect(await (await post("search-warm", search)).json()).toEqual({
    outcome: "stopped",
  });
});
