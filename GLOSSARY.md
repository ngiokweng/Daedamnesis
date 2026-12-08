# Daedamnesis

Daedamnesis preserves reusable knowledge extracted from reverse engineering so that future analysis can find and apply it with less cost and greater confidence.

## Knowledge

**Extraction**:
The distillation of reusable knowledge from a reverse-engineering analysis into **Extraction Drafts**.
_Avoid_: Session dump, transcript capture

**Extraction Draft**:
A proposed **Experience** with any associated **Bundle** descriptions or references, prepared for comparison with existing knowledge and review before admission.
_Avoid_: Admitted Experience, Verification

**Admission**:
The decision to add an **Experience** to Daedamnesis after its originating analysis has been reviewed; admission does not claim that the Experience is universally valid.
_Avoid_: Certification, publication

**Experience**:
A reusable, independently retrievable unit of reverse-engineering knowledge whose usefulness is established through analysis use and iteration, and which describes its applicability, conclusion or method.
_Avoid_: Memory, note, candidate

**Bundle**:
A reusable tool or script package associated with one or more **Experiences**, maintained and versioned independently, with explicit usage instructions and environment dependencies.
_Avoid_: Attachment, helper, plugin

**Usage Contract**:
The instructions and environment requirements needed to use a **Bundle**; it describes how an external tool can execute the Bundle without making execution part of Daedamnesis.
_Avoid_: Runner API, plugin interface

**Verification**:
An assessment that an **Experience** was useful or appropriate in a particular analysis context; it is contextual evidence, not a universal guarantee or a mandatory attachment.
_Avoid_: Approval, confidence score, certification

**Feedback**:
An observation from applying an **Experience** to a concrete analysis situation, recording whether it helped, mismatched, or proved irrelevant so that the Experience, its **Applicability**, or retrieval can be refined. Feedback has a submitter's initial classification and a separate triage status.
_Avoid_: Rating, vote

**Retrieval Trace**:
The captured context for a retrieval decision, including the query, candidate set, Applicability matches, ranking factors, and index or retrieval-rule version needed to diagnose a later Feedback report.
_Avoid_: Search log, debug dump

**Feedback Triage**:
The process of reviewing a Feedback report against its **Retrieval Trace** and analysis outcome, confirming or reclassifying its cause without automatically changing the underlying **Experience**.
_Avoid_: Auto-classification, confidence score

**Triage Status**:
The state of a Feedback diagnosis, such as reported, confirmed, reclassified, or unresolved; it records how certain the system is about the submitted category.
_Avoid_: Experience state, lifecycle state

**Revision Record**:
A concise account of a meaningful change to an **Experience**, including the reason, triggering **Feedback**, and resulting change, retained for recovery and interpretation without preserving every text edit.
_Avoid_: Version dump, audit log

**Applicability**:
The conditions under which an **Experience** is relevant to a reverse-engineering situation, including its analysis domain, platform, format, toolchain, or analysis stage.
_Avoid_: Tag, scope

**Active**:
The lifecycle state of an **Experience** that may be returned as a preferred result when its **Applicability** matches.
_Avoid_: Approved, current

**Deprecated**:
The lifecycle state of an **Experience** that remains discoverable for history or comparison but should not be preferred for new analysis.
_Avoid_: Disabled, invalid

**Retired**:
The lifecycle state of an **Experience** that is no longer recommended for use but remains retained for historical interpretation.
_Avoid_: Deleted, erased
