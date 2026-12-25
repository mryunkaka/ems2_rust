-- Apply after the Roxwood cPanel cutover. Keep historical records absent from the local tables.
BEGIN;
SET LOCAL search_path=public;
SET LOCAL lock_timeout='3s';
CREATE OR REPLACE VIEW public.dashboard_work_sessions WITH (security_invoker=true) AS
 SELECT s.user_id AS local_user_id, 'local:'||s.user_id::text AS source_key, lower(u.unit_code) AS unit_code,
        s.medic_name::text AS medic_name,s.session_start,s.session_end,s.duration_seconds::bigint AS duration_seconds
 FROM user_farmasi_sessions s JOIN user_rh u ON u.id=s.user_id
 UNION ALL
 SELECT e.local_user_id,'source:'||e.source_user_id::text,e.unit_code,e.medic_name,e.session_start,e.session_end,e.duration_seconds
 FROM ems2_work_session_snapshots e WHERE NOT EXISTS (
   SELECT FROM user_farmasi_sessions s WHERE s.user_id=e.local_user_id AND s.session_start=e.session_start);
CREATE OR REPLACE VIEW public.dashboard_salary WITH (security_invoker=true) AS
 SELECT l.medic_user_id,l.medic_name::text AS medic_name,lower(coalesce(l.unit_code,'roxwood')) AS unit_code,
        l.period_start,l.period_end,l.bonus_40
 FROM effective_salary l WHERE NOT EXISTS (
   SELECT FROM ems2_salary_snapshots e WHERE NOT e.source_present
     AND lower(e.unit_code) IS NOT DISTINCT FROM lower(l.unit_code)
     AND e.period_start=l.period_start AND e.period_end=l.period_end
     AND lower(trim(e.medic_name))=lower(trim(l.medic_name)))
 UNION ALL
 SELECT e.medic_user_id,e.medic_name,lower(e.unit_code),e.period_start,e.period_end,e.bonus_40
 FROM ems2_current_salary_snapshots e WHERE NOT EXISTS (
   SELECT FROM effective_salary l WHERE lower(coalesce(l.unit_code,'roxwood'))=lower(coalesce(e.unit_code,'roxwood'))
     AND l.period_start=e.period_start AND l.period_end=e.period_end
     AND (l.medic_user_id=e.medic_user_id OR ((l.medic_user_id IS NULL OR e.medic_user_id IS NULL)
       AND lower(trim(l.medic_name))=lower(trim(e.medic_name)))));
DO $$ BEGIN
 IF (SELECT count(*) FROM dashboard_salary)<>(SELECT count(*) FROM effective_salary)
 OR (SELECT count(*) FROM dashboard_work_sessions)<>(SELECT count(*) FROM user_farmasi_sessions)
 THEN RAISE EXCEPTION 'Unexpected coverage or duplicate'; END IF;
END $$;
COMMIT;
