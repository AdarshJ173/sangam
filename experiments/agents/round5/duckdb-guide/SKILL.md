---
name: duckdb
description: Answer questions about large raw files (JSON lines, CSV, logs) fast and correctly with the DuckDB 2.0.1 command line, by loading the needed columns once and querying the saved table.
---

# DuckDB CLI for big raw files

Run and checked on 2.0.1 (4 cores, 15 GB). No extension is needed.

## The way to work

1. **Look**: `ls -l data; head -c 1500 data/f`. Then `duckdb -list -c "describe from 'data/f.jsonl'"` and `from 'data/f.csv' limit 5`.
2. **Load once** into a database file: only the columns you may need, typed, long text left out or reduced to what you ask of it.
3. **Answer** every question from the table (0.1 s each). Put several queries in one call.

Measured on 400 to 480 MB files: one field straight from raw JSON 0.3 s, CSV join 0.5 s; loading 8 to 10 JSON columns 1.7 s, 4 CSV columns 1.2 s, a log with regexes 6 s; each later query 0.07 to 0.3 s. So query the file directly for a single question, make a table when more will follow. If a later question needs another column, load again.

```bash
duckdb w.duckdb -list -noheader <<'SQL'
create or replace table ord as
  select id, cust, amt, ts from read_csv('data/orders.csv');
select count(*), count(amt), min(ts), max(ts) from ord;  -- check the load
select cust, sum(amt) s from ord group by cust order by s desc, cust limit 3;
SQL
```

Use a quoted heredoc (`<<'SQL'`): the shell then leaves `$`, `\d` and quotes alone. Later: `duckdb w.duckdb -list -noheader -c "..."`. One process can write a database at a time ("Could not set lock"); several can read with `-readonly`.

## Output

- `-list -noheader` prints bare `a|b` rows; add `-separator ,` or `-separator $'\t'`. `-csv` quotes where needed. `-json`, `-jsonlines` too. NULL prints as `NULL`; `-nullvalue ''` changes it.
- **With no format flag** the CLI may enter "agent mode" (markdown): over 1000 rows it shows only the first and last 20, and cuts cells at 500 characters. A format flag avoids that and the startup line.
- No progress bar appears when output goes to a pipe or file. On a terminal: `set enable_progress_bar=false;`
- To a file: `copy (select ...) to 'out.csv' (header false, delimiter ',');` (NULL is written empty). Don't copy to /dev/stdout; it can overwrite earlier output.
- After an error in a heredoc, later statements still run; `-bail` stops. Errors can quote a huge line: add `2>&1 | cut -c1-300`.
- Rows come in no fixed order after group by or join: always `order by`, plus a tie-breaker.

Decimals: `round(x,2)` drops trailing zeros (`12.3`), and doubles show noise (`0.30000000000000004`). For exactly two places: `printf('%.2f', round(x,2))`, or `x::decimal(18,2)`. Load money as `decimal(12,2)` for exact sums; half then rounds up (2.675 gives 2.68, as a double 2.67). `printf('%.2f', 3)` fails on an integer (a sum or count too): use `x::double` or `::decimal(18,2)`. `printf('%d',n)`, `printf('%.1f%%',p)`, `format('{:,}',n)` for 1,234,567. `7/2` is 3.5, `7//2` is 3. `2.5::double::int` is 2 and `'12.5'::int` is 13: use `floor` or `trunc` to cut.

## JSON lines

Give `columns` yourself. Automatic types come from the first 20,480 rows: a key that first appears later is **silently missing**, a type change later is an error. With `columns`, a missing key is NULL, unlisted keys are skipped, structs may list just the fields you want.

```bash
duckdb w.duckdb -list -noheader <<'SQL'
create or replace table ev as
select id, type, created_at, actor.login as login,
       try_cast(actor.id as bigint) as actor_id,   -- sometimes number, sometimes text
       repo.name as repo, payload.size as size, payload.commits as commits, tags,
       length(body) as body_len
from read_ndjson('data/events.jsonl', ignore_errors=true, columns={
  id:'BIGINT', type:'VARCHAR', created_at:'TIMESTAMPTZ',
  actor:'STRUCT(login VARCHAR, id VARCHAR)', repo:'STRUCT(name VARCHAR)',
  payload:'STRUCT(size INT, commits STRUCT(sha VARCHAR, msg VARCHAR)[])',
  tags:'VARCHAR[]', body:'VARCHAR'});
select count(*), count(id), count(size), count(tags) from ev;
-- one row per list element
select c.msg, count(*) n from ev, unnest(commits) u(c) group by 1 order by n desc, 1 limit 3;
select tag, count(distinct login) from ev, unnest(tags) u(tag) group by 1 order by 1;
SQL
```

- `, unnest(list) u(x)` drops rows whose list is NULL or empty. To keep them: `left join unnest(list) u(x) on true`.
- Lists: `len(l)`, `l[1]` (from 1), `'a' in l`, `list_sum([c.q for c in items])`, `list_filter(l, lambda x: x > 1)`. The old `x -> x > 1` is an error.
- Mixed types: read as `VARCHAR`, then `try_cast`. Unknown shape: type `JSON`, then `j->>'k'` (text), `j->'k'` (JSON), `j->>'$.a[0]."odd key"'` (from 0).
- Object with changing keys: type `MAP(VARCHAR,INT)`, read `m['k']`, or `unnest(map_entries(m)) u(e)` with `e.key, e.value`.
- Key absent or null? `json_exists(json,'$.a')` on `read_ndjson_objects(file)`, which gives one column `json`. All keys: `select k.key, count(*) from read_ndjson_objects('f'), json_each(json) k group by 1`.
- `ignore_errors=true`: a wrongly typed field becomes NULL, a broken line becomes a row of NULLs that **still counts** (use `where id is not null`). To see or rescue such lines, read them as text (see Logs) and use `try(line->>'id')`; `json_valid(line)` finds them.
- "maximum_object_size exceeded": `maximum_object_size=200000000`. One big array: `read_json('f.json')`; `{"rows":[...]}`: `select unnest(rows) from read_json(...)`.

## CSV

`from 'data/f.csv'` detects separator, header, quotes, types, LF, CRLF and CR-only line ends, and skips a BOM. Check `describe` and 5 rows: when a line has fewer fields than the rest it may **silently** return whole lines as one column (cure: `null_padding=true`), or take a title line as the header (cure: `skip=2`).

```bash
duckdb w.duckdb -list -noheader <<'SQL'
create or replace table raw_s as      -- everything as text, lossless
  from read_csv('data/sales.csv', skip=2, header=true, all_varchar=true, nullstr=['','N/A']);
create or replace table sales as
select "Order ID"::int as id,
  try_cast(regexp_replace("Total (USD)", '[$,]', '', 'g') as decimal(12,2)) as total,
  try_strptime("Date", '%d/%m/%Y')::date as day, "Zip" as zip
from raw_s;
select count(*), count(total), count(day) from sales;
select r."Date" from raw_s r join sales s on r."Order ID"::int = s.id
where s.day is null and r."Date" is not null limit 5;      -- what failed to parse
SQL
```

- Header names: double quotes, spelled as `describe` shows (outer spaces are trimmed, a repeated name becomes `Date_1`, an empty one `column2`). `normalize_names=true` gives `total_usd`. Your own: `names=['a','b']`.
- **Bug to avoid**: `try_cast(v as int)` straight on `read_csv` can still stop with "Could not convert string", because the cast is moved into the reader. Load text into a table first, as above, or write `try_cast(trim(v) as int)`.
- A column turned bad after the sample: `types={'v':'VARCHAR'}`, or `sample_size=-1` to look at every row. Codes with leading zeros stay text by themselves.
- Dates such as 03/04/2024 are read as **day/month** if nothing proves otherwise. US files: `dateformat='%m/%d/%Y'`.
- `decimal_separator=','`, `thousands='.'`, `comment='#'`, `delim=';'`.
- Several files: `read_csv('data/p*.csv', union_by_name=true, filename=true)`. Without `union_by_name`, columns missing from the first file are dropped, and one missing from a later file is an error. `.gz` is read as is.
- "not utf-8 encoded": `encoding='latin-1'` (or `'utf-16'`). `ignore_errors=true` drops such rows silently.
- Rows too long, stray quotes, mixed line ends: `strict_mode=false`, or `ignore_errors=true, store_rejects=true` and then `from reject_errors` in the same session.

## Joins

Load lookup files as tables too. Check the key first: duplicates in the lookup multiply rows, and unmatched keys vanish.

```bash
duckdb w.duckdb -list -noheader <<'SQL'
create or replace table cust as from 'data/cust.csv';
select count(*) - count(distinct cust) from cust;                    -- want 0
select count(*) from ord anti join cust using (cust);                -- orders with no match
select coalesce(c.region,'(none)') r, count(*), sum(amt)::decimal(18,2)
from ord left join cust c using (cust) group by 1 order by 1;
SQL
```

Clean both sides alike: `on lower(trim(a.k)) = lower(trim(b.k))`. `semi join` keeps rows that have a match. `not in (subquery)` returns nothing if the subquery holds a NULL: use `anti join`. Latest earlier row: `a asof join b on a.t >= b.t`.

## Logs and records of several lines

Read one line per row, with a separator that cannot occur, no quotes, and latin-1, which accepts any byte. Parse in the same pass. In a table, `rowid` is the line number from 0, in file order.

```bash
duckdb w.duckdb -list -noheader <<'SQL'
create or replace table lines as
select line, h.ts <> '' as start,
  try_cast(replace(h.ts, ',', '.') as timestamp) as ts, h.lvl, h.svc,
  try_cast(h.ms as int) as ms,
  nullif(regexp_extract(line, '^([\w.]+(?:Error|Exception))\b', 1), '') as exc
from (select line, regexp_extract(line,
    '^(\d{4}-\d\d-\d\d \d\d:\d\d:\d\d,\d+) +(\w+) +\[[^\]]*\] (\S+) - (?:.*? took (\d+) ms)?',
    ['ts','lvl','svc','ms']) h
  from read_csv('data/app.log', columns={line:'VARCHAR'}, auto_detect=false, header=false,
    delim=E'\x1d\x1e', quote='', escape='', strict_mode=false, encoding='latin-1'));
select count(*), count_if(start) from lines;           -- compare with wc -l
select line from lines where not coalesce(start,false) and line not like E'\t%' limit 5;

create or replace table recs as                        -- one row per record
select rec, min(ln) ln, count(*) n, max(ts) ts, max(lvl) lvl, max(svc) svc, max(ms) ms,
       arg_min(exc, ln) as exc                         -- first one that is not NULL
from (select rowid ln, * exclude (line),
        count(*) filter (start) over (rows unbounded preceding) as rec from lines)
group by rec;                                          -- rec 0: lines before the first record
select exc, count(*) from recs where lvl='ERROR' group by 1 order by 2 desc, 1;

select string_agg(coalesce(l.line,''), chr(10) order by l.rowid)   -- full text of one record
from lines l join (from recs where exc is not null order by ln limit 1) r
  on l.rowid between r.ln and r.ln + r.n - 1;
SQL
```

- The window **without `order by`** runs in file order as a stream: 350 MB of memory for 7 million lines, against 2 GB with `order by rowid`, same result. Only use it directly on a table or file, not after a join or group by.
- Don't join the text of all records with `string_agg` (4.7 GB for a 480 MB log). Take flags per line (`max(ms)`, `bool_or(line like '%x%')`), and build text only for the records you print. `string_agg` needs its own `order by`, or lines get mixed up; it skips NULLs.
- A blank line is NULL. `regexp_extract` gives `''`, not NULL, if nothing matches.
- More rows than `wc -l`: the reader also splits at a carriage return inside an LF file. Load again with this, using the same options: `tr '\r' ' ' < data/app.log | duckdb w.duckdb -c "create or replace table lines as select ... from read_csv('/dev/stdin', ...)"`.
- latin-1 shows UTF-8 letters as `Ã©`. To repair a printed value: `create macro u8(s) as decode(from_hex(array_to_string([printf('%02x',ord(c)) for c in string_split(s,'')],'')),'replace')`. Or leave `encoding` out: faster (0.3 s against 1.3 s for 420 MB), but a bad byte is then an error, or with `ignore_errors=true` a NULL line.
- "Maximum line size exceeded": `max_line_size=100000000`.

## Regular expressions

RE2: no lookahead, no backreferences in the pattern. `regexp_matches(s,p)` finds p anywhere, `regexp_matches(s,p,'i')` ignores case; `similar to` must match the whole string. `regexp_extract(s,p,1)` is group 1; with `['a','b']` it returns a struct, one pass for all fields. `regexp_extract_all(s,p,1)` gives a list. `regexp_replace(s,p,r)` changes only the first match: add `'g'`; groups are `\1`. In `'...'` write `\d` once; only `E'...'` treats backslashes specially. For plain text `contains(s,'x')` or `like '%x%'` is quicker; `split_part(s,' ',3)` too.

## Dates and time zones

- For text with an offset or `Z` use `TIMESTAMPTZ`. `'...T23:30:00-05:00'::timestamp` **drops the offset** without a word.
- `hour(t)`, `t::date`, `date_trunc` on TIMESTAMPTZ follow the session zone: begin with `set timezone='UTC';`. Local time: `t at time zone 'America/New_York'`. A UTC value without zone: `ts at time zone 'UTC' at time zone 'Asia/Tokyo'`.
- `strptime('10/Oct/2023:13:55:36 -0700','%d/%b/%Y:%H:%M:%S %z')`; `%I:%M %p` for AM/PM, `%g` for milliseconds; `try_strptime(s,['%d/%m/%Y','%Y-%m-%d'])` tries several. Seconds: `to_timestamp(n)`; milliseconds: `epoch_ms(n)`.
- `strftime(t,'%Y-%m-%d %H:%M')`, `date_trunc('month',t)::date`, `time_bucket(interval 15 minute,t)`, `isodow` (Monday 1), `dayofweek` (Sunday 0), `dayname`. `epoch(b-a)` is seconds; `date_diff('day',a,b)` counts midnights, `date_sub` full days.
- Ranges: `t >= '2024-01-01' and t < '2024-02-01'`; `between` with a day as end loses that day's hours.

## Top n, ties, quantiles, distinct

```bash
duckdb w.duckdb -list -noheader <<'SQL'
-- top 3 with ties
select cust, count(*) c from ord group by 1 qualify rank() over (order by c desc) <= 3 order by c desc, 1;
-- best row per group
select cust, id, amt from ord qualify row_number() over (partition by cust order by amt desc, id) = 1 order by amt desc, id limit 3;
select median(amt), quantile_cont(amt,0.95), quantile_disc(amt,0.95), count(distinct cust) from ord;
select cust, count(*) c, printf('%.1f%%', 100.0*count(*)/sum(count(*)) over ()) from ord group by 1 order by 2 desc, 1 limit 2;
SQL
```

`quantile_cont` interpolates (numpy's default), `quantile_disc` is nearest rank, a real value. On a DECIMAL column `median` and `quantile_cont` cut the result to its places: cast to double first. `count(distinct (a,b))` for pairs. `max_by(k,n)` picks any one of tied rows. In `qualify`, an alias equal to a column name means the column: use a new name. `count(x)` skips NULL, `sum` of no rows is NULL (`coalesce`), `x <> 'a'` drops NULLs (`is distinct from` keeps them). Sort is by bytes: `Z` before `a`. Remove repeats: `select distinct on (id) ... order by id, ts desc`.

## Before you answer

Rows loaded against `wc -l`; values lost by `try_cast` (`count(*) - count(x)`, look at a few); join misses; the zone; the asked order, ties and rounding.
