CREATE TABLE IF NOT EXISTS observations (
  observed INTEGER PRIMARY KEY CHECK(observed BETWEEN 1700000000 AND 4294967295),
  inventory TEXT NOT NULL CHECK(length(inventory)<=1024 AND json_array_length(inventory)=25 AND json_extract(inventory,'$[0]') IS observed),
  days TEXT NOT NULL CHECK(length(days)<=4096 AND json_array_length(days)=30)
) STRICT;
