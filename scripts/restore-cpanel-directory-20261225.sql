BEGIN;
SET LOCAL search_path=public;
SET LOCAL lock_timeout='3s';
CREATE OR REPLACE VIEW dashboard_roster_medical_assignments WITH (security_invoker=true) AS
WITH records AS (
 SELECT r.id,r.record_code,r.doctor_id,r.operasi_type,r.source_provider,r.source_hospital
 FROM medical_records r WHERE coalesce(r.visibility_scope,'standard')='standard'
), current_roles AS (
 SELECT id AS record_id,doctor_id AS user_id,'dpjp'::text AS role,operasi_type::text AS operation_type,doctor_id
 FROM records WHERE doctor_id IS NOT NULL
 UNION ALL
 SELECT r.id,a.assistant_user_id,'assistant'::text,r.operasi_type::text,r.doctor_id
 FROM records r JOIN effective_medical_record_assistants a ON a.medical_record_id=r.id
)
SELECT * FROM current_roles
UNION ALL
SELECT r.id,a.user_id,a.role,m.operation_type,coalesce(r.doctor_id,m.doctor_user_id)
FROM records r JOIN ems2_roster_record_memberships m ON m.record_code=r.record_code
JOIN ems2_roster_record_assignments a ON a.source_id=m.source_id
JOIN user_rh u ON u.id=a.user_id AND lower(coalesce(u.unit_code,'roxwood'))=lower(r.source_hospital)
WHERE r.source_provider='medical_center' AND (a.role<>'dpjp' OR r.doctor_id IS NULL)
 AND NOT EXISTS(SELECT FROM current_roles c WHERE c.record_id=r.id AND c.user_id=a.user_id AND c.role=a.role);
DO $$ BEGIN
 IF EXISTS(SELECT FROM dashboard_roster_medical_assignments GROUP BY record_id,user_id,role HAVING count(*)>1)
 OR EXISTS(SELECT FROM dashboard_roster_medical_assignments d JOIN medical_records r ON r.id=d.record_id
 WHERE r.visibility_scope IS DISTINCT FROM 'standard' AND r.visibility_scope IS NOT NULL)
 THEN RAISE EXCEPTION 'Duplicate or private assignment'; END IF;
END $$;
COMMIT;
