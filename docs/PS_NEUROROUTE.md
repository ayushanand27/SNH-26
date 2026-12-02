# Problem statement 02, SNH-AI-02: NeuroRoute

**NeuroRoute: Self-Optimizing AI Inference Architecture**

A summary of the problem statement this project answers. The full text as pasted on 1 Dec 2026 is in [PROBLEM.md](PROBLEM.md).

## The problem

Most AI systems use one fixed architecture:

```text
Input → Model → Output
```

Different inputs need very different amounts of compute. A simple query can waste a large model, while a difficult query may need several models, tools, retrieval or multimodal reasoning.

## The challenge

Build an adaptive inference system that designs its own computational pathway for each input. For every input the system decides:

- which model runs;
- whether retrieval is needed;
- whether vision or audio processing is needed;
- whether an external tool is invoked;
- whether another model verifies the result;
- how much compute budget is allocated;
- when to stop reasoning.

## Required architecture

```text
Input → Complexity Estimator → Model/Tool Graph Generation → Execution → Confidence Check → Escalation/Termination
```

## Examples given in the statement

| Request | Pathway | Indicative latency |
|---------|---------|-------------------:|
| Easy | Small model | about 120 ms |
| Moderate | RAG plus a medium model | about 600 ms |
| High-risk | Multiple models plus verification | about 2.5 s |

These latencies are the statement's examples, not targets measured by this repo.

## Expected output

The submission should demonstrate:

1. At least 3 computational components or models.
2. Dynamic routing.
3. Confidence estimation.
4. Cost and latency tracking.
5. Automatic escalation.
6. Measurable improvement over a fixed pipeline.

How this repo meets each point, and what is still open, is in [PS_ALIGNMENT.md](PS_ALIGNMENT.md).
