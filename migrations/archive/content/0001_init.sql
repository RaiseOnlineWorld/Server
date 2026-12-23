-- Import bookkeeping (spec 11.1.1, 18.4): written by the import tool, one row per imported table.
CREATE TABLE content.import_meta (
    table_name    text PRIMARY KEY,
    client_build  text NOT NULL,
    row_count     bigint NOT NULL,
    source_sha256 text NOT NULL,
    imported_at   timestamptz NOT NULL
);

-- Identity of the imported client build; exactly one row.
CREATE TABLE content.build_info (
    id           smallint PRIMARY KEY CHECK (id = 1),
    client_build text NOT NULL
);
