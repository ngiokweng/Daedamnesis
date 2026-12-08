# Idempotent agent writes

Knowledge mutations support caller-supplied request identifiers because an AI agent may retry after a successful write whose response was lost. Repeating an identifier with the same operation and payload returns the original result without repeating its effects; reusing it with a different operation or payload is rejected. This protects Experience admission and Feedback recording from accidental duplicates while preserving the ability to intentionally create distinct records with similar content using distinct requests.
