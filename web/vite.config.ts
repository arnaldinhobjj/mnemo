import { defineConfig, type Plugin } from "vite";

/** Where the page may connect: Claude, and nothing else. */
const CLAUDE = "https://api.anthropic.com";

const policy = (dev: boolean): Plugin => ({
  name: "content-security-policy",
  transformIndexHtml: (html) => {
    const rules = [
      "default-src 'none'",
      "script-src 'self' 'wasm-unsafe-eval'",
      "style-src 'self' 'unsafe-inline'",
      "font-src 'self'",
      "img-src 'self' data: blob:",
      `connect-src 'self' ${CLAUDE}`,
      "frame-src 'self'",
      "manifest-src 'self'",
      "base-uri 'none'",
      "form-action 'none'",
    ];
    return html.replace(
      "%CSP%",
      dev ? "" : `<meta http-equiv="Content-Security-Policy" content="${rules.join("; ")}" />`,
    );
  },
});

// `VITE_CLAUDE_URL=/claude` sends lessons to the stand-in Claude (scripts/mock_claude.py).
const proxy = {
  "/claude": {
    target: process.env.MOCK_CLAUDE ?? "http://127.0.0.1:8765",
    changeOrigin: true,
    rewrite: (p: string) => p.replace(/^\/claude/, ""),
  },
};

export default defineConfig(({ command }) => ({
  base: "./",
  plugins: [policy(command === "serve")],
  oxc: { jsx: { runtime: "automatic", importSource: "preact" } },
  build: { target: "es2022", assetsInlineLimit: 0, chunkSizeWarningLimit: 900 },
  server: { proxy },
  preview: { proxy },
}));
