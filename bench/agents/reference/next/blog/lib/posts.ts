import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const dir = join(process.cwd(), "content/posts");

export type Post = { slug: string; title: string; date: string; description: string; body: string };

export function posts(): Post[] {
  return readdirSync(dir)
    .filter((file) => file.endsWith(".md"))
    .map((file) => {
      const [, head, body] = readFileSync(join(dir, file), "utf8").match(/^---\n([\s\S]*?)\n---\n([\s\S]*)$/)!;
      const fields = Object.fromEntries(
        head.split("\n").map((line) => [line.slice(0, line.indexOf(":")), line.slice(line.indexOf(":") + 1).trim()]),
      );
      return { slug: file.slice(0, -3), title: fields.title, date: fields.date, description: fields.description, body };
    })
    .sort((a, b) => b.date.localeCompare(a.date));
}

const escape = (text: string) => text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

const inline = (text: string) =>
  escape(text)
    .replace(/\*\*(.+?)\*\*/g, "<strong>$1</strong>")
    .replace(/\[([^\]]+)\]\((https?:[^)\s]+)\)/g, '<a href="$2">$1</a>');

export function html(markdown: string): string {
  return markdown
    .split(/(^```[\s\S]*?^```$)/m)
    .map((part) => {
      if (part.startsWith("```")) return `<pre><code>${escape(part.split("\n").slice(1, -1).join("\n"))}</code></pre>`;
      return part
        .split(/\n{2,}/)
        .map((block) => block.trim())
        .filter(Boolean)
        .map((block) => {
          const heading = block.match(/^(#{2,6}) (.*)$/);
          if (heading) return `<h${heading[1].length}>${inline(heading[2])}</h${heading[1].length}>`;
          if (block.startsWith("- ")) return `<ul>${block.split("\n").map((l) => `<li>${inline(l.slice(2))}</li>`).join("")}</ul>`;
          return `<p>${inline(block)}</p>`;
        })
        .join("\n");
    })
    .join("\n");
}
