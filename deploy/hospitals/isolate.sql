SET LOCAL row_security = on;
-- Apply once after cloning the empty public schema into alta.
SET LOCAL search_path TO pg_catalog;
SET LOCAL session_replication_role = replica;
INSERT INTO alta.user_rh SELECT * FROM public.user_rh WHERE lower(unit_code)='alta';
UPDATE alta.user_rh SET api_token=NULL,remember_token=NULL,can_view_all_units=0;
-- The switch identity has no usable password or copy of the programmer's private files.
INSERT INTO alta.user_rh(id,full_name,pin,role,division,position,unit_code,can_view_all_units,is_verified,is_active)
SELECT id,full_name,'!',role,division,position,'alta',0,1,1 FROM public.user_rh
WHERE id=5 AND full_name='dr. Programmer Roxwood' AND role='Director' AND is_active=1 AND is_verified=1;
DO $$
DECLARE t record; condition text; n bigint; seq text;
BEGIN
 IF NOT EXISTS(SELECT 1 FROM alta.user_rh WHERE id=5) THEN RAISE EXCEPTION 'Missing switch identity'; END IF;
 FOR t IN SELECT tablename FROM pg_tables WHERE schemaname='public' LOOP
    condition := NULL;
    IF EXISTS(SELECT FROM information_schema.columns WHERE table_schema='public' AND table_name=t.tablename AND column_name='unit_code') THEN
      condition := 'lower(unit_code)=''alta''';
    ELSIF t.tablename IN ('user_farmasi_sessions','user_farmasi_status','user_inbox','user_inbox_state','user_document_recoveries') THEN
      condition := 'user_id IN (130,134)';
    ELSIF t.tablename IN ('medical_record_integrations','medical_center_source_cache','medical_record_api_sync_runs','ems2_medical_integration_source_snapshots','ems2_medical_center_mirror_links') THEN
      condition := 'lower(hospital_code)=''alta''';
    ELSIF t.tablename='live_chat_messages' THEN
      condition := 'lower(sender_unit)=''alta'' OR user_id IN (130,134)';
    ELSIF t.tablename='medical_records' THEN
      condition := 'lower(source_hospital)=''alta''';
    ELSIF t.tablename IN ('login_devices','remember_tokens','sessions') THEN
      condition := 'user_id::text IN (''130'',''134'')';
    END IF;
    IF t.tablename IN ('salary','ems2_salary_snapshots','sales') THEN
      condition := condition || ' OR medic_user_id IN (130,134)';
    END IF;
    IF condition IS NOT NULL THEN
      IF t.tablename NOT IN ('user_rh','login_devices','remember_tokens','sessions','document_files') THEN
        IF t.tablename IN ('salary','ems2_salary_snapshots') THEN
          EXECUTE format('INSERT INTO alta.%I SELECT * FROM public.%I WHERE unit_code=''alta''', t.tablename,t.tablename);
        ELSE
        EXECUTE format('INSERT INTO alta.%I SELECT * FROM public.%I WHERE %s', t.tablename,t.tablename,condition);
        END IF;
      END IF;
      EXECUTE format('ALTER TABLE public.%I ENABLE ROW LEVEL SECURITY',t.tablename);
      EXECUTE format('CREATE POLICY hospital_rows ON public.%I TO ems_rox USING ((%s) IS NOT TRUE) WITH CHECK ((%s) IS NOT TRUE)',t.tablename,condition,condition);
    END IF;
 END LOOP;
 FOREACH condition IN ARRAY ARRAY['migrations','medical_regulations','interview_criteria','position_promotion_requirements','system_ai_prompt_templates','disciplinary_reduction_settings','disciplinary_medical_reduction_settings','restaurant_settings','recruitment_portal_settings','farmasi_online_settings'] LOOP
   EXECUTE format('INSERT INTO alta.%I SELECT * FROM public.%I',condition,condition);
 END LOOP;
 FOR t IN SELECT table_name,column_name FROM information_schema.columns
  WHERE table_schema='alta' AND table_name IN ('position_promotion_requirements','system_ai_prompt_templates','disciplinary_reduction_settings','disciplinary_medical_reduction_settings','restaurant_settings','recruitment_portal_settings','farmasi_online_settings')
  AND column_name IN ('created_by','updated_by','updated_by_user_id') LOOP
   EXECUTE format('UPDATE alta.%I SET %I=NULL',t.table_name,t.column_name);
 END LOOP;
 FOR t IN SELECT c.table_name FROM information_schema.columns c JOIN pg_tables p ON p.schemaname=c.table_schema AND p.tablename=c.table_name WHERE c.table_schema='alta' AND c.column_name='unit_code' LOOP
   EXECUTE format('UPDATE alta.%I SET unit_code=''alta'' WHERE unit_code IS DISTINCT FROM ''alta''',t.table_name);
   EXECUTE format('ALTER TABLE alta.%I ALTER COLUMN unit_code SET DEFAULT ''alta''',t.table_name);
   EXECUTE format('ALTER TABLE alta.%I ADD CONSTRAINT local_hospital CHECK (unit_code=''alta'')',t.table_name);
 END LOOP;
 FOR t IN SELECT table_name,column_name FROM information_schema.columns WHERE table_schema='alta' AND (is_identity='YES' OR column_default LIKE 'nextval(%') LOOP
   seq:=pg_get_serial_sequence(format('alta.%I',t.table_name),t.column_name);
   IF seq IS NOT NULL THEN
     EXECUTE format('SELECT max(%I) FROM alta.%I',t.column_name,t.table_name) INTO n;
     IF n IS NOT NULL THEN PERFORM setval(seq::regclass, greatest(n,1)); END IF;
   END IF;
 END LOOP;
 FOR t IN SELECT viewname FROM pg_views WHERE schemaname='public' LOOP
   EXECUTE format('ALTER VIEW public.%I SET (security_invoker=true)',t.viewname);
 END LOOP;
END $$;
UPDATE alta.recruitment_portal_settings SET is_open=0,closed_message=replace(closed_message,'Roxwood','Alta'), current_batch=1;
UPDATE alta.system_ai_prompt_templates SET system_prompt=replace(system_prompt,'Roxwood','Alta'),user_prompt_template=replace(user_prompt_template,'Roxwood','Alta');
INSERT INTO alta.shared_music_playback(id) VALUES(1);
UPDATE public.user_rh SET can_view_all_units=0 WHERE can_view_all_units=1;
SET LOCAL session_replication_role = origin;
CREATE FUNCTION alta.programmer_device_valid(digest text) RETURNS boolean LANGUAGE sql SECURITY DEFINER SET search_path=pg_catalog AS $$
 SELECT EXISTS(SELECT FROM public.login_devices d JOIN public.user_rh u ON u.id=d.user_id
   WHERE u.id=5 AND u.full_name='dr. Programmer Roxwood' AND u.role='Director' AND u.is_active=1 AND u.is_verified=1
   AND u.unit_code='roxwood' AND d.token_hash=digest AND d.expires_at>CURRENT_TIMESTAMP)
$$;
CREATE FUNCTION alta.revoke_programmer_device(digest text) RETURNS void LANGUAGE sql SECURITY DEFINER SET search_path=pg_catalog AS $$
 UPDATE public.login_devices SET expires_at=CURRENT_TIMESTAMP WHERE user_id=5 AND token_hash=digest
$$;
REVOKE ALL ON FUNCTION alta.programmer_device_valid(text),alta.revoke_programmer_device(text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION alta.programmer_device_valid(text),alta.revoke_programmer_device(text) TO ems_alta;
GRANT USAGE ON SCHEMA alta TO ems_alta;
GRANT SELECT,INSERT,UPDATE,DELETE ON ALL TABLES IN SCHEMA alta TO ems_alta;
GRANT USAGE, SELECT,UPDATE ON ALL SEQUENCES IN SCHEMA alta TO ems_alta;
GRANT USAGE ON SCHEMA public TO ems_rox;
GRANT SELECT,INSERT,UPDATE,DELETE ON ALL TABLES IN SCHEMA public TO ems_rox;
GRANT USAGE, SELECT,UPDATE ON ALL SEQUENCES IN SCHEMA public TO ems_rox;
ALTER DEFAULT PRIVILEGES FOR ROLE ems2_app IN SCHEMA public GRANT SELECT,INSERT,UPDATE,DELETE ON TABLES TO ems_rox;
ALTER DEFAULT PRIVILEGES FOR ROLE ems2_app IN SCHEMA public GRANT USAGE,SELECT,UPDATE ON SEQUENCES TO ems_rox;
ALTER ROLE ems_alta SET search_path=alta;
ALTER ROLE ems_rox SET search_path=public;
-- The login used by each web server cannot delegate cross-hospital access.
CREATE FUNCTION public.guard_hospital_account() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
 IF coalesce(NEW.can_view_all_units,0)<>0 OR
   (NEW.id<>5 AND lower(regexp_replace(NEW.full_name,'[.[:space:]]','','g')) IN
   ('programmerroxwood','drprogrammerroxwood','programmeralta','drprogrammeralta')) THEN
   RAISE EXCEPTION 'Reserved account or permission';
 END IF;
 IF TG_OP='UPDATE' AND OLD.id=5 AND (NEW.id<>5 OR NEW.full_name<>OLD.full_name OR NEW.role<>OLD.role OR NEW.unit_code IS DISTINCT FROM OLD.unit_code) THEN
   RAISE EXCEPTION 'Reserved switch identity';
 END IF;
 RETURN NEW;
END $$;
CREATE TRIGGER protect_hospital_account BEFORE INSERT OR UPDATE ON public.user_rh FOR EACH ROW WHEN (current_user='ems_rox') EXECUTE FUNCTION public.guard_hospital_account();
CREATE TRIGGER protect_hospital_account BEFORE INSERT OR UPDATE ON alta.user_rh FOR EACH ROW EXECUTE FUNCTION public.guard_hospital_account();
REVOKE ALL ON SCHEMA alta FROM PUBLIC;
GRANT USAGE ON SCHEMA alta TO ems_alta;
