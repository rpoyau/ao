# Independent sequential consumer of the passive frame stream.
function bad() {failed=1;exit 1}
NR==1 && $1=="begin" && $2==1 && $3==31 && $4==4 {
    for(i=2;i<=7;i++) header[i]="@"$i
    h=$7
    next
}
done {bad()}
$1=="binding" && !cut {b++;next}
$1=="cut" && !pending && !reached && $2==cut+1 {cut++;pending=1;n=0;next}
$1=="event" && pending && NF==11 && $2==cut {
    if($3 in level)bad()
    if(cut==1) {
        if(n || $4!=0 || $11!=$6) bad()
    } else if(level[$4]!=cut-1 || vertex[$4]!=$6 || $11!=path[$4]","$6)bad()
    level[$3]=cut;vertex[$3]=$7;path[$3]=$11;n++;events++
    next
}
$1=="seal" && pending && $2==cut && n && $3==n {pending=0;next}
$1=="horizon" && !pending && !reached && cut==h && $2==h {reached=1;next}
$1=="result" && reached {results++;next}
$1=="commit" && reached && $8==events && $9==b && $10==results {
    for(i=2;i<=7;i++)if(header[i]!="@"$i)bad()
    done=1;next
}
{bad()}
END {
    if(failed || !done || !results || !b)exit 1
    printf "PASS %d cuts, %d occurrences, %d bindings, %d horizon results\n",cut,events,b,results
}
