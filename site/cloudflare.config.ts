import { defineConfig } from "cf/config";

export default defineConfig({
  worker: {
    name: "ethscriptions-rust-site",
    compatibilityDate: "2026-12-01",
    // A preview is served at `<name>.ethscriptions-rust.wgw.lol`: `pr-<number>` for a pull request, and `nightly` for `master`.
    domains: [{ hostname: "ethscriptions-rust.wgw.lol", production: true, previews: true }],
    workersDev: false,
    previewUrls: false,
    assets: {
      // Blume links pages without a trailing slash.
      htmlHandling: "drop-trailing-slash",
      notFoundHandling: "404-page",
    },
  },
});
