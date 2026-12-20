WITH
  cutoff(t) AS (VALUES (unixepoch('now'))),
  fleet(node) AS (VALUES ('mac'), ('thinkpad-e480'), ('vps')),
  samples AS (
    SELECT m.*,
           (observed - (t - 86400) - 1) / 300 AS slot,
           observed - LAG(observed) OVER (PARTITION BY node ORDER BY observed) AS gap
    FROM machine_metrics m, cutoff
    WHERE observed > t - 86400 AND observed <= t
  )
SELECT fleet.node, 1 AS window_version, t AS as_of, COUNT(s.observed) AS n,
       COUNT(DISTINCT s.observed) AS distinct_n, COUNT(DISTINCT slot) AS slots_5m,
       MAX(gap) AS max_gap_s, MIN(s.observed) AS first, MAX(s.observed) AS last,
       EXISTS(SELECT 1 FROM machine_metrics f WHERE f.node=fleet.node AND f.observed>t) AS has_future,
       1 AS capacity_version,
       COUNT(DISTINCT CASE WHEN cpu_bp BETWEEN 0 AND 10000 AND memory_total > 0
           AND memory_available BETWEEN 0 AND memory_total THEN slot END) AS cpu_ram_slots,
       COUNT(DISTINCT CASE WHEN root_total>0 AND root_available BETWEEN 0 AND root_total THEN slot END) AS disk_slots,
       MAX(cpu_bp) AS cpu_peak_bp,
       AVG(CASE WHEN cpu_bp BETWEEN 0 AND 10000 THEN cpu_bp END)/100.0 cpu_avg, MAX(cpu_bp)/100.0 cpu_max,
       MAX(memory_total) mem_total_max_bytes, ROUND(MAX(memory_total)/1073741824.0,1) mem_gb,
       ROUND(MAX(1.0* (memory_total-memory_available)/memory_total)*100,1) mem_used_max,
       MIN(CASE WHEN memory_total>0 AND memory_available BETWEEN 0 AND memory_total THEN memory_available END) mem_avail_min_bytes,
       ROUND(MIN(CASE WHEN memory_total>0 AND memory_available BETWEEN 0 AND memory_total THEN memory_available END)/1073741824.0,2) mem_avail_min_gb,
       -- Compare available to floor(total * 15/100) or floor(total * 30/100)
       -- without overflowing SQLite's signed integer or rounding a ratio.
       MAX(CASE WHEN memory_total>0 AND memory_available BETWEEN 0 AND memory_total THEN CASE
           WHEN memory_available <= (memory_total/100)*15 + ((memory_total%100)*15)/100 THEN 2
           WHEN memory_available <= (memory_total/100)*30 + ((memory_total%100)*30)/100 THEN 1
           ELSE 0 END END) ram_band,
       ROUND(MAX(swap_used)/1048576.0,0) swap_mb_max, ROUND(MAX(swap_total)/1048576.0,0) swap_total_mb,
       MAX(CASE WHEN swap_used BETWEEN 0 AND swap_total THEN CASE
           WHEN swap_total>0 AND swap_used >= swap_total/4 + (swap_total%4!=0) THEN 2
           WHEN swap_used >= 268435456 THEN 1 ELSE 0 END END) swap_band,
       ROUND(AVG(load1_x100)/100.0,2) load1_avg,
       MAX(psi_memory_bp)/100.0 psi_mem_max, MAX(psi_io_bp)/100.0 psi_io_max,
       MAX(temp_dc)/10.0 temp_max, MAX(mem_pressure) mp_max,
       MAX(thermal) thermal_max, MIN(cpu_limit_pct) cpu_limit_min,
       MIN(CASE WHEN root_total>0 AND root_available BETWEEN 0 AND root_total THEN root_available END) disk_free_min_bytes,
       ROUND(MIN(root_available)/1e9,1) disk_free_min_gb
FROM fleet CROSS JOIN cutoff LEFT JOIN samples s ON s.node=fleet.node
GROUP BY fleet.node, t ORDER BY fleet.node
