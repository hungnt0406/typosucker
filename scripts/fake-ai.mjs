// A fake OpenAI-compatible endpoint for manual runs: node scripts/fake-ai.mjs [port]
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

createServer((req, res) => {
  req.resume();
  req.on("end", () => {
    const ok = req.method === "POST" && req.url?.endsWith("/chat/completions");
    res.writeHead(ok ? 200 : 404, { "content-type": "application/json" });
    res.end(JSON.stringify(ok ? { choices: [{ message: { content: JSON.stringify(answer) } }] } : { error: { message: "not found" } }));
  });
}).listen(port, () => console.log(`fake AI on http://localhost:${port}/v1`));
