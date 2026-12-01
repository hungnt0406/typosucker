// A fake OpenAI-compatible endpoint for manual runs: node scripts/fake-ai.mjs [port] [--delay <ms>]
// Point Settings at http://localhost:<port>/v1 with any model name. It always
// answers with the same result, written for the text "She go to school yesterday".
import { createServer } from "node:http";

const port = Number(process.argv[2] ?? 8317);

const answer = {
  detected_language: "English",
  mistakes: [
    {
      start: 4,
      end: 6,
      wrong: "go",
      fix: "went",
      category: "verb tense",
      explanations: {
        English: "'yesterday' puts the sentence in the past, so the verb must be 'went'.",
        Vietnamese: "'yesterday' cho thấy câu ở quá khứ, nên động từ phải là 'went'.",
      },
    },
  ],
  corrected: "She went to school yesterday",
  styles: {
    casual: "She went to school yesterday",
    elegant: "She attended school yesterday",
    fun: "She zoomed off to school yesterday",
    professional: "She attended school on the previous day",
  },
  suggestions: [
    {
      title: "attend instead of go to",
      example: "She attended school.",
      explanations: { English: "'attend' sounds more formal.", Vietnamese: "'attend' nghe trang trọng hơn." },
    },
    {
      title: "off to",
      example: "She was off to school.",
      explanations: { English: "A relaxed way to say someone is leaving.", Vietnamese: "Cách nói thân mật khi ai đó đang đi." },
    },
    {
      title: "the previous day",
      example: "She went to school the previous day.",
      explanations: { English: "A formal form of 'yesterday'.", Vietnamese: "Cách nói trang trọng của 'yesterday'." },
    },
  ],
};

// `--delay <ms>`: pause between the pieces of a streamed answer (default 0).
const delayAt = process.argv.indexOf("--delay");
const delay = delayAt > 0 ? Number(process.argv[delayAt + 1]) : 0;

const PIECES = 40;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// The answer text cut into about PIECES pieces (by characters, so no character is split).
function pieces() {
  const chars = Array.from(JSON.stringify(answer));
  const size = Math.ceil(chars.length / PIECES);
  const out = [];
  for (let i = 0; i < chars.length; i += size) out.push(chars.slice(i, i + size).join(""));
  return out;
}

async function stream(res) {
  res.writeHead(200, { "content-type": "text/event-stream" });
  for (const p of pieces()) {
    res.write(`data: ${JSON.stringify({ choices: [{ delta: { content: p } }] })}\n\n`);
    if (delay > 0) await sleep(delay);
  }
  res.end("data: [DONE]\n\n");
}

createServer((req, res) => {
  const chunks = [];
  req.on("data", (c) => chunks.push(c));
  req.on("end", () => {
    const ok = req.method === "POST" && req.url?.endsWith("/chat/completions");
    let wantsStream = false;
    try {
      wantsStream = JSON.parse(Buffer.concat(chunks).toString()).stream === true;
    } catch {}
    if (ok && wantsStream) return void stream(res);
    res.writeHead(ok ? 200 : 404, { "content-type": "application/json" });
    res.end(JSON.stringify(ok ? { choices: [{ message: { content: JSON.stringify(answer) } }] } : { error: { message: "not found" } }));
  });
}).listen(port, () => console.log(`fake AI on http://localhost:${port}/v1`));
