-- Overlays personalizados: importados (archivos en custom-overlays/<id>/) o vinculados a una carpeta del usuario.
-- Su configuración va en overlay_config (con el mismo id), como la de los integrados.
CREATE TABLE custom_overlays (
    id         TEXT    PRIMARY KEY,                 -- custom-<uuid>
    token      TEXT    NOT NULL UNIQUE,             -- va en la URL del overlay (/o/<token>/)
    source     TEXT    NOT NULL CHECK (source IN ('imported', 'linked')),
    path       TEXT,                                -- carpeta vinculada
    manifest   TEXT    NOT NULL,                    -- JSON del manifiesto validado
    state      TEXT,                                -- estado propio del overlay (HB.state), JSON
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL
);
