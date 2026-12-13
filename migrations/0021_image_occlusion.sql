-- Images for occlusion cards, stored once by content hash. Raster formats only:
-- SVG can carry script and is refused at the API.
CREATE TABLE review_image (
    id uuid PRIMARY KEY,
    sha256 bytea NOT NULL UNIQUE CHECK (octet_length(sha256) = 32),
    media_type text NOT NULL CHECK (media_type IN ('image/png', 'image/jpeg', 'image/webp')),
    data bytea NOT NULL CHECK (octet_length(data) BETWEEN 1 AND 5242880),
    created_at bigint NOT NULL
);

-- An occlusion card hides one region of an image. `occlusion` holds every mask on the
-- image as fractions of its width and height, and which one this card asks about.
ALTER TABLE review_item DROP CONSTRAINT review_item_kind_check;
ALTER TABLE review_item
    ADD CONSTRAINT review_item_kind_check CHECK (kind IN ('basic', 'cloze', 'free_recall', 'image_occlusion')),
    ADD COLUMN image_id uuid REFERENCES review_image,
    ADD COLUMN occlusion jsonb,
    ADD CONSTRAINT review_item_occlusion_shape CHECK (
        (kind = 'image_occlusion') = (image_id IS NOT NULL)
        AND (image_id IS NULL) = (occlusion IS NULL)
        AND (occlusion IS NULL OR (jsonb_typeof(occlusion->'masks') = 'array'
            AND jsonb_typeof(occlusion->'active') = 'number'))
    );
