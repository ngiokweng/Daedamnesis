# Feedback-driven admission and lifecycle

Daedamnesis admits an **Experience** after its originating reverse-engineering analysis has been reviewed (a trusted automated pipeline may explicitly perform that review), without requiring a formal Verification attachment that could become process-only ceremony. Use in later analyses produces contextual **Feedback**; that feedback may refine applicability, content, retrieval, or a Bundle, and drives the `active`, `deprecated`, and `retired` lifecycle states. This preserves the iterative nature of reverse-engineering knowledge while avoiding a false claim of universal proof.

Routine removal uses `retired`, preserving the Experience and its contextual evidence. Permanent deletion is a separate operation initially limited to Experiences that no other record references; referenced Experiences remain retained so that prior reports and analysis evidence can still be interpreted.

## Considered Options

- Require a durable Verification artifact for every Experience: rejected because a one-time artifact cannot establish future applicability and would encourage formalism.
- Admit unreviewed candidates: rejected because the system's knowledge boundary is intended to contain reviewed, reusable knowledge.
