import DOMPurify from "dompurify";
import { marked } from "marked";

const clean = DOMPurify(window);
// Links leave Mnemo in a tab of their own, without saying where they came from.
clean.addHook("afterSanitizeAttributes", (n) => {
  if (n.tagName === "A") {
    n.setAttribute("target", "_blank");
    n.setAttribute("rel", "noopener noreferrer");
  }
});

/** A reply's Markdown as HTML that is safe to show: Claude's words never run. */
export function html(text: string): string {
  return clean.sanitize(marked.parse(text, { async: false, gfm: true, breaks: false }), {
    USE_PROFILES: { html: true },
    FORBID_TAGS: ["style", "form", "input", "button", "textarea", "select", "img", "video", "audio", "source"],
    FORBID_ATTR: ["style", "class", "id", "name"],
  });
}
