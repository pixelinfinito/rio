import type { ManifestIndex } from "./snapshot";
import type { Env } from "./types";

export const SMALL_WARM_MIB = 6144;

/** Decide once, before Workflow creation. Both the UUID and the sealed
 * manifest are server-owned. Missing metadata always keeps the full tier. */
export function smallWarmReview(
  env: Env,
  id: string,
  trees: ManifestIndex["trees"],
): boolean {
  const percent = env.WARM_SANDBOX_PERCENT;
  if (
    env.RUNNER_BACKEND !== "sandbox" ||
    !env.WARM_SANDBOX ||
    !percent ||
    !/^(?:[1-9]\d?|100)$/.test(percent) ||
    !/^[\da-f]{8}-/i.test(id) ||
    Number.parseInt(id.slice(0, 8), 16) / 2 ** 32 >= Number(percent) / 100
  )
    return false;
  return [trees?.base, trees?.head].every(
    (tree) =>
      tree &&
      Number.isSafeInteger(tree.bytes) &&
      tree.bytes >= 0 &&
      tree.bytes <= 448 * 1024 * 1024 &&
      Number.isSafeInteger(tree.paths) &&
      tree.paths >= 0 &&
      tree.paths <= 30000,
  );
}

// This is a sizing heuristic, not a permission check or a Python parser.
// Short, direct JSON/TOML inspections are common during review. Keep modules,
// scripts, wrappers and general-purpose interpreter jobs on the full tier.
function inlineReader(command: string[]): boolean {
  if (
    command.length !== 3 ||
    !/^(?:\/usr\/bin\/)?python3$/.test(command[0]) ||
    command[1] !== "-c"
  )
    return false;
  const code = command[2];
  if (
    code.length > 2048 ||
    !/^\s*import\s/.test(code) ||
    !/\b(?:json|tomllib)\.loads?\s*\(/.test(code) ||
    !/\b(?:open|read_text|read_bytes)\s*\(/.test(code) ||
    /\b(?:__import__|exec|eval)\b/.test(code)
  )
    return false;
  // Keep unfamiliar dependencies and multiline imports on the full tier.
  for (const [, names] of code.matchAll(/\bimport\s+([^;\n#]+)/g))
    if (
      !names
        .split(",")
        .every((name) =>
          /^(?:json|tomllib|pathlib|collections|re|zlib)$/.test(name.trim()),
        )
    )
      return false;
  return true;
}

export function smallWarmCommand(command: string[]): boolean {
  return (
    /^(?:\/(?:usr\/)?bin\/)?(?:cat|wc|stat|pwd|true|false|readlink|sha256sum|sha1sum|md5sum)$/.test(
      command[0],
    ) || inlineReader(command)
  );
}

// Cap address space at 1.5 GiB per Python reader. RLIMIT_NPROC counts tasks
// for the real UID. Each reader inherits the limit and cannot fork or start
// threads. The executor itself remains free to launch both slots.
// Apply only inside the small sandbox. The queued argv and audit stay intact.
export function smallWarmArgv(command: string[]): string[] {
  if (!inlineReader(command)) return command;
  const bytes = 1536 * 1024 ** 2;
  return [
    "/usr/bin/prlimit",
    `--as=${bytes}:${bytes}`,
    "--nproc=1:1",
    "--",
    ...command,
  ];
}

export function warmNamespace(env: Env, small?: boolean) {
  return (small && env.WARM_SANDBOX) || env.SANDBOX;
}
