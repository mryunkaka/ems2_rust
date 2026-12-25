use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"DO $migration$
DECLARE mismatches integer;
BEGIN
    LOCK TABLE packages IN SHARE ROW EXCLUSIVE MODE;
    IF NOT EXISTS (SELECT 1 FROM packages) THEN
        RETURN;
    END IF;
    WITH expected(id, name, bandage_qty, ifaks_qty, painkiller_qty, old_price, new_price) AS (
        VALUES (32, '10 BANDAGE', 10, 0, 0, 550, 450),
            (25, '10 IFAKS STRESS', 0, 10, 0, 1200, 1000),
            (30, '10 PAINKILLER', 0, 0, 10, 1200, 1000),
            (33, '15 BANDAGE', 15, 0, 0, 825, 675),
            (21, '2 IFAKS STRESS', 0, 2, 0, 240, 200),
            (26, '2 PAINKILLER', 0, 0, 2, 240, 200),
            (34, '20 BANDAGE', 20, 0, 0, 1100, 900),
            (35, '25 BANDAGE', 25, 0, 0, 1375, 1125),
            (36, '30 BANDAGE', 30, 0, 0, 1650, 1350),
            (22, '4 IFAKS STRESS', 0, 4, 0, 480, 400),
            (27, '4 PAINKILLER', 0, 0, 4, 480, 400),
            (31, '5 BANDAGE', 5, 0, 0, 275, 225),
            (23, '6 IFAKS STRESS', 0, 6, 0, 720, 600),
            (28, '6 PAINKILLER', 0, 0, 6, 720, 600),
            (24, '8 IFAKS STRESS', 0, 8, 0, 960, 800),
            (29, '8 PAINKILLER', 0, 0, 8, 960, 800),
            (19, 'PAKET A', 15, 5, 5, 2000, 1600),
            (20, 'PAKET B', 30, 10, 10, 4000, 3250)
    )
    SELECT COUNT(*) INTO mismatches FROM expected e LEFT JOIN packages p ON p.id = e.id
    WHERE p.id IS NULL OR p.name IS DISTINCT FROM e.name
       OR p.bandage_qty IS DISTINCT FROM e.bandage_qty OR p.ifaks_qty IS DISTINCT FROM e.ifaks_qty
       OR p.painkiller_qty IS DISTINCT FROM e.painkiller_qty
       OR COALESCE(p.unit_code, 'roxwood') <> 'roxwood' OR p.price NOT IN (e.old_price, e.new_price);
    IF mismatches <> 0 THEN
        RAISE EXCEPTION 'Pharmacy package price migration has % conflicting rows', mismatches;
    END IF;
    WITH expected(id, name, bandage_qty, ifaks_qty, painkiller_qty, old_price, new_price) AS (
        VALUES (32, '10 BANDAGE', 10, 0, 0, 550, 450),
            (25, '10 IFAKS STRESS', 0, 10, 0, 1200, 1000),
            (30, '10 PAINKILLER', 0, 0, 10, 1200, 1000),
            (33, '15 BANDAGE', 15, 0, 0, 825, 675),
            (21, '2 IFAKS STRESS', 0, 2, 0, 240, 200),
            (26, '2 PAINKILLER', 0, 0, 2, 240, 200),
            (34, '20 BANDAGE', 20, 0, 0, 1100, 900),
            (35, '25 BANDAGE', 25, 0, 0, 1375, 1125),
            (36, '30 BANDAGE', 30, 0, 0, 1650, 1350),
            (22, '4 IFAKS STRESS', 0, 4, 0, 480, 400),
            (27, '4 PAINKILLER', 0, 0, 4, 480, 400),
            (31, '5 BANDAGE', 5, 0, 0, 275, 225),
            (23, '6 IFAKS STRESS', 0, 6, 0, 720, 600),
            (28, '6 PAINKILLER', 0, 0, 6, 720, 600),
            (24, '8 IFAKS STRESS', 0, 8, 0, 960, 800),
            (29, '8 PAINKILLER', 0, 0, 8, 960, 800),
            (19, 'PAKET A', 15, 5, 5, 2000, 1600),
            (20, 'PAKET B', 30, 10, 10, 4000, 3250)
    )
    UPDATE packages p SET price = e.new_price FROM expected e WHERE p.id = e.id AND p.price = e.old_price;
END $migration$;"#).statement().await?;
    Ok(())
}
