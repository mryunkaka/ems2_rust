-- Rebuild only missing projections of imported secretary documents, without changing originals.
BEGIN;
SET LOCAL lock_timeout='3s';
SELECT pg_advisory_xact_lock(1804202623);
WITH docs AS (
 SELECT r.*,c.id AS cid,c.unit_code,a.file_path
 FROM secretary_file_records r
 JOIN general_affair_cooperations c ON r.keywords='ga_cooperation_input,cooperation_id:'||c.id
   AND r.counterparty_name=c.institution_name AND c.unit_code='roxwood'
 JOIN user_rh u ON u.id=r.created_by AND u.unit_code=c.unit_code
 JOIN secretary_file_record_attachments a ON a.record_id=r.id AND a.file_name='KTA'
 WHERE r.file_category='cooperation' AND r.id BETWEEN 154 AND 217 AND c.id IN (5,6)
 AND NOT EXISTS(SELECT FROM ems2_cooperation_input_source_links l WHERE l.source_id=r.id)
 AND NOT EXISTS(SELECT FROM general_affair_cooperation_inputs i WHERE i.source_id=r.id OR i.code=r.file_code)
), inserted AS (
 INSERT INTO general_affair_cooperation_inputs(source_id,code,unit_code,cooperation_id,document_at,
 input_by,input_by_name,setting_snapshot,quota_snapshot,medicine_total,status,notes,updated_by,created_at)
 SELECT id,file_code,unit_code,cid,document_date+document_time,created_by,title,
 '{}'::jsonb,'-',0,CASE WHEN status='draft' THEN 'pending' ELSE status END,description,paid_by,created_at
 FROM docs RETURNING id,source_id
)
INSERT INTO ems2_cooperation_input_source_links(source_id,input_id,source_snapshot)
SELECT d.id,i.id,jsonb_build_object('code',d.file_code,'title',d.title,'date',d.document_date,
 'time',d.document_time,'status',d.status,'notes',d.description,'cooperation_id',d.cid,'unit',d.unit_code,
 'paid_by',d.paid_by,'paid_at',d.paid_at,'kta_path',d.file_path)
FROM inserted i JOIN docs d ON d.id=i.source_id;
DO $$ BEGIN
 IF (SELECT count(*) FROM general_affair_cooperation_inputs i JOIN secretary_file_records r ON r.file_code=i.code
 WHERE i.unit_code='roxwood' AND i.cooperation_id=6 AND r.document_date BETWEEN '2026-12-01' AND '2026-12-31' AND r.id<=217)<>22
 THEN RAISE EXCEPTION 'December count mismatch'; END IF;
END $$;
COMMIT;
