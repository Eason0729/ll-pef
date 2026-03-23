CREATE TEMP TABLE fast_slow AS SELECT * FROM "result.csv" WHERE algo=='fast_slow';
CREATE TEMP TABLE twice_traversal AS SELECT * FROM "result.csv" WHERE algo=='twice_traversal';

SELECT len, mean_l1_i_misses, mean_l1_i_misses/len AS ratio FROM fast_slow;

-- ┌────────────────────────────────┐
-- │ len                    bigint  │
-- │ algo                   varchar │
-- │ samples                bigint  │
-- │ mean_cycles            bigint  │
-- │ median_cycles          bigint  │
-- │ min_cycles             bigint  │
-- │ p95_cycles             bigint  │
-- │ mean_l1_d_misses       bigint  │
-- │ mean_l1_i_misses       bigint  │
-- │ mean_ll_misses         bigint  │
-- │ mean_dtlb_load_misses  bigint  │
-- │ mean_dtlb_store_misses bigint  │
-- │ cycles_per_instruction double  │
-- └────────────────────────────────┘

D SELECT len, mean_l1_d_misses, len * 1.5 AS expected_l1_d_miss FROM fast_slow;
-- ┌─────────┬──────────────────┬────────────────────┐
-- │   len   │ mean_l1_d_misses │ expected_l1_d_miss │
-- │  int64  │      int64       │   decimal(21,1)    │
-- ├─────────┼──────────────────┼────────────────────┤
-- │     128 │               81 │              192.0 │
-- │     256 │               81 │              384.0 │
-- │     512 │              116 │              768.0 │
-- │    1024 │              326 │             1536.0 │
-- │    2048 │             1707 │             3072.0 │
-- │    4096 │             5807 │             6144.0 │
-- │    8192 │            12488 │            12288.0 │
-- │   16384 │            24892 │            24576.0 │
-- │   32768 │            49633 │            49152.0 │
-- │   65536 │            84439 │            98304.0 │
-- │  131072 │           177064 │           196608.0 │
-- │  262144 │           352901 │           393216.0 │
-- │  524288 │           693635 │           786432.0 │
-- │ 1048576 │          1390953 │          1572864.0 │
-- └─────────┴──────────────────┴────────────────────┘
