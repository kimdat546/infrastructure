INSERT INTO observations (observed, inventory, days)
SELECT ?1, ?2, ?3
WHERE NOT EXISTS (SELECT 1 FROM observations WHERE observed >= ?1);
