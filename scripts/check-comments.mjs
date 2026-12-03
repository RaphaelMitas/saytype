import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";

const SLASH_COMMENT = /(^|[\s{(,;])(\/\/|\/\*)/;
const HASH_COMMENT = /(^|\s)#(?![!\[])/;
const MARKUP_COMMENT = /<!--/;
const COMMENT_BY_EXTENSION = {
  ts: SLASH_COMMENT,
  tsx: SLASH_COMMENT,
  mjs: SLASH_COMMENT,
  rs: SLASH_COMMENT,
  swift: SLASH_COMMENT,
  css: /(^|[\s{(,;])\/\*/,
  py: HASH_COMMENT,
  spec: HASH_COMMENT,
  sh: HASH_COMMENT,
  yml: HASH_COMMENT,
  yaml: HASH_COMMENT,
  toml: HASH_COMMENT,
  txt: HASH_COMMENT,
  gitignore: HASH_COMMENT,
  html: MARKUP_COMMENT,
  plist: MARKUP_COMMENT,
};
const DIRECTIVE = /^\/\/\/ <reference /;
const ALLOWED_MARKDOWN = new Set(["README.md"]);

const files = execFileSync("git", ["ls-files", "--cached", "--others", "--exclude-standard"], {
  encoding: "utf8",
})
  .split("\n")
  .filter((file) => existsSync(file));

const markdownViolations = files
  .filter((file) => file.endsWith(".md") && !ALLOWED_MARKDOWN.has(file))
  .map((file) => `${file}: Markdown file`);

const commentViolations = files.flatMap((file) => {
  const comment = COMMENT_BY_EXTENSION[file.split(".").pop()];
  if (!comment) return [];
  return readFileSync(file, "utf8")
    .split("\n")
    .flatMap((line, index) =>
      comment.test(line) && !DIRECTIVE.test(line) ? [`${file}:${index + 1}: ${line.trim()}`] : [],
    );
});

const violations = [...markdownViolations, ...commentViolations];

if (violations.length > 0) {
  console.error(violations.join("\n"));
  console.error(
    "\nComments and Markdown files other than README.md are banned. Code it properly: if the code needs explaining, rename or restructure it until it doesn't; if it works around a problem, fix the problem now. Lint suppressions count as comments: fix what the rule flags instead.",
  );
  process.exit(1);
}
