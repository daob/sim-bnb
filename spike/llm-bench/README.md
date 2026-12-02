# LLM bench spike

One HTML page that answers: can a small open model write SimBnB guest text in the player's browser fast enough, and how big is the download?

It loads a model with [WebLLM](https://github.com/mlc-ai/web-llm) 0.2.89 on WebGPU, then writes guest reviews from engine-decided "guest cards" (stars, highlight and complaint are fixed; the model only writes the prose). Most runs use JSON-schema-constrained decoding; every third run is free text, to compare. Every output goes through the validator, and failures fall back to a template.

## Run it

It needs a real web origin (not `file://`, which has no Cache Storage) and a browser with WebGPU (Chrome or Edge 113+, Safari 26+).

```sh
cd spike/llm-bench
python3 -m http.server 8765
# open http://localhost:8765
```

Pick a model, press **Load model and run**, then **Copy results JSON**. URL parameters work too: `?model=Qwen3-0.6B&n=6&autorun=1`.

The first run downloads the model from Hugging Face; later runs load from the browser cache, so the page reports cold and warm load times separately.

## What it measures

- Download size: summed from the model's `ndarray-cache.json` plus the WebGPU kernel library.
- Load time, cold or cached.
- Time to first token, prefill tok/s and decode tok/s, as reported by WebLLM.
- Seconds per review and the validation pass rate, JSON mode vs free text.

## Results

Mac mini (Apple Silicon, Metal 3, `shader-f16`), Chrome, WebLLM 0.2.89, 2 December 2026. 9 reviews per model (6 JSON-schema, 3 free text), after one warm-up. Load times are first visit (cold download) unless marked.

| Model (q4f16) | Download | Load, cold | Load, cached | Decode tok/s | Prefill tok/s | Time to first token | s / review | Passed validator |
|---|---|---|---|---|---|---|---|---|
| Qwen3 0.6B | 326 MB | 19.8 s | 1.1 s | 76 | 1,490 | 0.11 s | 1.0 | 9/9 |
| Qwen3.5 0.8B | 411 MB | 22.9 s | – | 46 | 830 | 0.20 s | 1.7 | 8/9 |
| Qwen3 1.7B | 929 MB | 47.4 s | – | 48 | 670 | 0.25 s | 1.5 | 9/9 |

JSON-schema decoding cost nothing measurable: decode speed was within 3% of free text for every model.

### What we learned

- **Speed is not the problem.** A 60 to 90 token review takes 1 to 1.7 s on this machine, so a whole day of reviews for a small B&B generates in seconds in the background. Load from cache is about 1 s.
- **Quality is the problem at 0.6B.** Qwen3 0.6B produced valid JSON every time, but the prose often bent the facts: "got a dog from the neighbors", "I got to cook some homemade stroopwafels", leaking the tone instruction ("Brief and precise."), and one mild swear in a title. Qwen3 1.7B read like real reviews and stuck to the facts, apart from inventing generic "staff". Qwen3.5 0.8B was slower than Qwen3 0.6B and invented places ("the top of the hill", "the countryside") and dropped complaints.
- **The first validator was too weak.** All of the above passed it. After the run we added two checks: the engine's complaint must appear in the text, and no sentence may repeat. A profanity list is still needed. Over-strict checks just mean more template fallbacks, which is safe.
- **Harness bug found:** Qwen3 emits an empty `<think></think>` block even with thinking turned off, which broke JSON parsing (0/6 valid on the first run). The page now strips it.
- **Recommendation:** default to Qwen3 1.7B on capable GPUs (about 930 MB, once) and Qwen3 0.6B as the small tier, with stronger validation. Next: run the same bench on a mid-range Windows laptop and on Safari, and try Gemma 3 1B and Llama 3.2 1B.
