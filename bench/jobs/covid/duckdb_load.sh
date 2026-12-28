duckdb -batch "$2" -c "create table covid as select * from read_csv('$1');"
