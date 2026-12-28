#!/bin/bash
# One pass over the log: writes w/{commits,reverts,reviews,reasons}.txt (fields separated by \x01), unless already there.
cd "$(dirname "$0")"; mkdir -p w out
[ -f w/done ] && exit 0
export LC_ALL=C
awk '
BEGIN{S="\001"}
function flush(){ if(h!="") print n S h S date S email S subj > "w/commits.txt"; if(inr||gotr) print n S reason > "w/reasons.txt" }
function between(s,  i,j,k){            # text between the last < and the last >
  j=0; for(k=length(s);k>0;k--) if(substr(s,k,1)==">"){j=k;break}
  i=0; for(k=length(s);k>0;k--) if(substr(s,k,1)=="<"){i=k;break}
  if(!i||!j||j<i){ print n S s > "w/odd.txt"; return "" }
  return tolower(substr(s,i+1,j-i-1)) }
/^commit /{flush(); n++; h=$2; date=email=subj=reason=""; have=gotr=inr=0; next}
/^Author:/{email=between($0); next}
/^Date:/{date=substr($0,9); next}
/^    /{
  m=substr($0,5)
  blank=(m ~ /^[ \t\r\v\f]*$/)
  if(!have && !blank){subj=m; have=1}
  if(inr){ if(blank) inr=0; else reason=reason " " m }
  else if(!gotr && index(m,"Reason for revert:")==1){gotr=1; inr=1; reason=substr(m,19)}
  if(index(m,"This reverts commit ")==1){ x=substr(m,21,40); if(length(x)==40 && x !~ /[^0-9a-f]/) print n S x > "w/reverts.txt"; else print n S m > "w/badrev.txt" }
  if(index(m,"Reviewed-by: ")==1) print n S between(m) > "w/reviews.txt"
  next}
/^$/{ if(inr) inr=0; next }
{ if($0 !~ /^Merge:/) print > "w/other.txt" }
END{flush()}' data/chromium-log.txt && touch w/done
