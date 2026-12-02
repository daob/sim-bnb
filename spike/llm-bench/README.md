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

| Date | Machine / browser | Model | Download | Load | Decode tok/s (JSON) | s / review | Valid (JSON) |
|---|---|---|---|---|---|---|---|
| | | | | | | | |
