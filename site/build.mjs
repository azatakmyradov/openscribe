import { readFileSync, writeFileSync } from 'node:fs';
import { marked } from 'marked';

const md = readFileSync(new URL('../PRIVACY.md', import.meta.url), 'utf8');
const body = marked.parse(md.replace(/^# .*\n/, ''));

writeFileSync(
  new URL('./public/privacy.html', import.meta.url),
  `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Privacy policy · OpenScribe</title>
<meta name="description" content="How OpenScribe and the OpenScribe Capture extension handle your data.">
<meta name="theme-color" content="#f4f2ed">
<link rel="icon" href="/icon.svg" type="image/svg+xml">
<link rel="stylesheet" href="/style.css">
</head>
<body>
<div class="wrap">
  <nav class="top">
    <a class="logo" href="/"><img src="/icon.svg" width="22" height="22" alt="">OpenScribe</a>
    <a href="/#how">How it works</a><a href="/#download">Download</a>
  </nav>
  <main class="prose">
    <p class="kicker">Privacy</p>
    <h1>Privacy policy</h1>
${body}  </main>
  <footer><span>OpenScribe</span><a href="/privacy">Privacy</a><a href="mailto:privacy@akmyradov.app">Contact</a></footer>
</div>
</body>
</html>
`,
);
