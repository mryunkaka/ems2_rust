use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE FUNCTION account_has_history(target integer) RETURNS boolean
    LANGUAGE plpgsql AS $$
    DECLARE ref record;
    DECLARE found_reference boolean;
    BEGIN
        FOR ref IN
            SELECT DISTINCT n.nspname AS schema_name, c.relname AS table_name, a.attname AS column_name
            FROM pg_attribute a
            JOIN pg_class c ON c.oid=a.attrelid
            JOIN pg_namespace n ON n.oid=c.relnamespace
            WHERE n.nspname='public' AND c.relkind IN ('r','p')
              AND c.relname NOT IN ('account_update_logs','sessions')
              AND a.attnum>0 AND NOT a.attisdropped AND a.atttypid IN (20,21,23)
              AND (a.attname='user_id' OR right(a.attname,8)='_user_id'
                OR a.attname IN ('hr_id','doctor_id','medic_id','assistant_id','dpjp_id',
                    'created_by','updated_by','approved_by','reviewed_by','verified_by',
                    'resigned_by','reactivated_by','cuti_approved_by','cuti_ended_by','documents_verified_by')
                OR EXISTS (SELECT 1 FROM pg_constraint f WHERE f.contype='f'
                    AND f.confrelid='public.user_rh'::regclass AND f.conrelid=c.oid
                    AND array_length(f.conkey,1)=1 AND f.conkey[1]=a.attnum))
        LOOP
            EXECUTE format('SELECT EXISTS (SELECT 1 FROM %I.%I WHERE %I = $1)',
                ref.schema_name,ref.table_name,ref.column_name) INTO found_reference USING target;
            IF found_reference THEN RETURN true; END IF;
        END LOOP;
        RETURN false;
    END $$"#).statement().await?;
    Ok(())
}
