duckdb -batch "$2" -c "create table crates as select * from read_json('$1', format='newline_delimited');"
