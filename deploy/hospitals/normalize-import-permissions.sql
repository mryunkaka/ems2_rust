-- Legacy cPanel exports may carry the retired cross-unit flag.
-- Only bulk imports in replica mode use this trigger. Normal writes retain the guard.
BEGIN;
SET LOCAL lock_timeout = '4s';
CREATE OR REPLACE FUNCTION public.normalize_import_permissions()
RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    NEW.can_view_all_units := 0;
    RETURN NEW;
END $$;
CREATE OR REPLACE TRIGGER normalize_import_permissions
BEFORE INSERT OR UPDATE OF can_view_all_units ON public.user_rh
FOR EACH ROW WHEN (NEW.can_view_all_units <> 0)
EXECUTE FUNCTION public.normalize_import_permissions();
ALTER TABLE public.user_rh ENABLE REPLICA TRIGGER normalize_import_permissions;
UPDATE public.user_rh SET can_view_all_units = 0 WHERE can_view_all_units <> 0;
COMMIT;
