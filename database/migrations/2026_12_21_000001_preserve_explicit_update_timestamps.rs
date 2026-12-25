use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(
        r#"DO $migration$
        DECLARE
          item record;
          clock_expression text;
          changed integer := 0;
        BEGIN
          FOR item IN
            SELECT DISTINCT p.proname, p.prosrc
            FROM pg_trigger t
            JOIN pg_proc p ON p.oid=t.tgfoid
            JOIN pg_namespace n ON n.oid=p.pronamespace
            WHERE n.nspname='public' AND NOT t.tgisinternal
              AND p.proname LIKE 'ems_touch_%'
              AND regexp_replace(p.prosrc, '\s', '', 'g') IN (
                'BEGINNEW."updated_at":=CURRENT_TIMESTAMP;RETURNNEW;END;',
                'BEGINNEW.updated_at:=CURRENT_TIMESTAMPATTIMEZONE''Asia/Jakarta'';RETURNNEW;END;'
              )
          LOOP
            clock_expression := CASE WHEN item.prosrc LIKE '%Asia/Jakarta%'
              THEN 'CURRENT_TIMESTAMP AT TIME ZONE ''Asia/Jakarta''' ELSE 'CURRENT_TIMESTAMP' END;
            EXECUTE format($definition$
              CREATE OR REPLACE FUNCTION public.%I() RETURNS trigger LANGUAGE plpgsql AS $body$
              BEGIN
                IF NEW.updated_at IS NOT DISTINCT FROM OLD.updated_at
                  AND to_jsonb(NEW) IS DISTINCT FROM to_jsonb(OLD) THEN
                  NEW.updated_at := %s;
                END IF;
                RETURN NEW;
              END;
              $body$
            $definition$, item.proname, clock_expression);
            changed := changed + 1;
          END LOOP;
          IF changed <> 63 THEN
            RAISE EXCEPTION 'Expected 63 timestamp functions, found %', changed;
          END IF;
        END;
        $migration$"#,
    )
    .statement()
    .await?;
    Ok(())
}
