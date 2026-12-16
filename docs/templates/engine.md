---
title: <engine>
type: engine
status: draft
engine: <name, as the front matter key of its runtime>
gpus: [<bench.db gpu.name of each card it was measured on>]
platforms: [linux]
updated: <yyyy-mm-dd>
---

# <engine>: configuration reference (draft)

Reference for <engine> (<what it is, its backend>) on <cards> under <OS>. It is not llama.cpp: its
settings are <keys, flags or run-config JSON>. Values were measured with <engine versions>. No run of it is
in `benchmarks/bench.db`, so each value states its date, its method and "not in bench.db"; the method of
each one is in the row or the section that states it.

**In short.** <what to do, and the size of the gain>

## 1. Engine facts

- **<fact>.** <what it means for a configuration, and how it was found (read in a source, measured, dated)>.

## 2. Settings

| key | value | evidence |
| --- | --- | --- |
| `<key>` | <the measured value on this setup> | <numbers against the alternative> (2026-mm-dd; not in bench.db) |

## 3. Choices that look better than they measure

| option | result |
| --- | --- |
| <option> | <what it measured, with its date> |

## 4. Profiling

<how to find where time goes before a setting is changed: the engine's own switches, then a profiler, and the method of a benchmark run on it>

## 5. Not yet measured (placeholders)

| parameter | current value | question | result |
| --- | --- | --- | --- |
| `<key>` | <value> | <what to measure> | TBD |
