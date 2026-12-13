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

// Only simple file readers from the runner's fixed PATH. An interpreter,
// build, wrapper or repository executable can need the full 12 GiB even
// for a tiny snapshot. This affects sizing only, never permission to run.
export function smallWarmCommand(command: string[]): boolean {
  return /^(?:\/(?:usr\/)?bin\/)?(?:cat|wc|stat|pwd|true|false|readlink|sha256sum|sha1sum|md5sum)$/.test(
    command[0],
  );
}

export function warmNamespace(env: Env, small?: boolean) {
  return (small && env.WARM_SANDBOX) || env.SANDBOX;
}
