-- Whether /subscription/form offers a group to visitors.
ALTER TABLE bm_contact_groups ADD COLUMN IF NOT EXISTS public_form SMALLINT NOT NULL DEFAULT 0;
