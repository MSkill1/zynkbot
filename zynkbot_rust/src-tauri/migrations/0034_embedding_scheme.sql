-- 2026-12-26. Which way a stored vector was made.
--
-- Until this version the app ran its sentence model with two of its inputs in the wrong
-- places (llm/local_embeddings.rs, `run_model`). A vector made that way cannot be compared
-- with one made the right way, so every stored vector is made again once. Each row now
-- says which scheme its vector was made with: NULL means "made before this column", and
-- `memory::renew_vectors` makes again every vector whose scheme is not this version's.
-- That also covers a memory that arrives by sync from a device on an older version and a
-- restore from an older backup, and it lets the work stop at any row and go on later.
--
-- A device's vectors are its own: the column is filled on each device and the rewrite is
-- not queued for sync.
ALTER TABLE memories ADD COLUMN embedding_scheme TEXT;
ALTER TABLE kb_chunks ADD COLUMN embedding_scheme TEXT;
