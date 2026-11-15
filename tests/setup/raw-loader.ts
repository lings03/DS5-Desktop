import { plugin } from "bun";
import { dirname, resolve } from "node:path";

/** Vite's `?raw` imports (the controller artwork) as plain strings under bun test. */
plugin({
  name: "vite-raw",
  setup(build) {
    build.onResolve({ filter: /\?raw$/ }, (args) => ({
      path: resolve(dirname(args.importer), args.path.replace(/\?raw$/, "")),
      namespace: "raw",
    }));
    build.onLoad({ filter: /.*/, namespace: "raw" }, async (args) => ({
      contents: `export default ${JSON.stringify(await Bun.file(args.path).text())};`,
      loader: "js",
    }));
  },
});
