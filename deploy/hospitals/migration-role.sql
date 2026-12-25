-- Run once as database administrator. Keep the migration login out of web/worker environments.
CREATE ROLE ems_alta_owner LOGIN;
ALTER ROLE ems_alta_owner SET search_path=alta;
ALTER SCHEMA alta OWNER TO ems_alta_owner;
DO $$
DECLARE r record;
BEGIN
 FOR r IN SELECT tablename FROM pg_tables WHERE schemaname='alta' LOOP
   EXECUTE format('ALTER TABLE alta.%I OWNER TO ems_alta_owner',r.tablename);
 END LOOP;
 FOR r IN SELECT viewname FROM pg_views WHERE schemaname='alta' LOOP
   EXECUTE format('ALTER VIEW alta.%I OWNER TO ems_alta_owner',r.viewname);
 END LOOP;
 FOR r IN SELECT oid::regprocedure AS signature FROM pg_proc WHERE pronamespace='alta'::regnamespace AND NOT prosecdef LOOP
   EXECUTE format('ALTER FUNCTION %s OWNER TO ems_alta_owner',r.signature);
 END LOOP;
END $$;
ALTER DEFAULT PRIVILEGES FOR ROLE ems_alta_owner IN SCHEMA alta GRANT SELECT,INSERT,UPDATE,DELETE ON TABLES TO ems_alta;
ALTER DEFAULT PRIVILEGES FOR ROLE ems_alta_owner IN SCHEMA alta GRANT USAGE,SELECT,UPDATE ON SEQUENCES TO ems_alta;
