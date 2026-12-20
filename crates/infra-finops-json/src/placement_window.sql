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
       ROUND(AVG(cpu_bp)/100.0,1) cpu_avg, ROUND(MAX(cpu_bp)/100.0,1) cpu_max,
       ROUND(MAX(memory_total)/1073741824.0,1) mem_gb,
       ROUND(MAX(1.0-1.0*memory_available/memory_total)*100,1) mem_used_max,
       ROUND(MIN(memory_available)/1073741824.0,2) mem_avail_min_gb,
       ROUND(MAX(swap_used)/1048576.0,0) swap_mb_max,
       ROUND(MAX(swap_total)/1048576.0,0) swap_total_mb,
       ROUND(AVG(load1_x100)/100.0,2) load1_avg,
       ROUND(MAX(psi_memory_bp)/100.0,2) psi_mem_max,
       ROUND(MAX(psi_io_bp)/100.0,2) psi_io_max,
       ROUND(MAX(temp_dc)/10.0,1) temp_max, MAX(mem_pressure) mp_max,
       MAX(thermal) thermal_max, MIN(cpu_limit_pct) cpu_limit_min,
       ROUND(MIN(root_available)/1e9,1) disk_free_min_gb
FROM fleet CROSS JOIN cutoff LEFT JOIN samples s ON s.node=fleet.node
GROUP BY fleet.node, t ORDER BY fleet.node
