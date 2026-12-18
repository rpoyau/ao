# Independent test only. Run after production has committed its outputs.
# LC_ALL=C awk -v depth=3 -f oracle.awk prefixes.tsv | LC_ALL=C sort
# The visible history includes the origin. IDs are opaque, root sentinel 0.
BEGIN {
    FS = OFS = "\t"
    if (depth == "") depth = 3
    if (depth !~ /^[0-9]+$/) fail("invalid history depth")
}
function fail(reason) {
    bad = 1
    print "prefix oracle: " reason > "/dev/stderr"
    exit 1
}
NR == 1 {
    if ($0 != "k\tid\tparent\ttoken\tbefore\tafter\ttip\tbip\tflip") fail("bad header")
    next
}
{
    e = "#" $2
    if (NF != 9 || $1 !~ /^[1-9][0-9]*$/ || e == "#0" || $2 == "" || e in cut)
        fail("bad or duplicate occurrence " e)
    if ($5 !~ /^[01][01][01][01]$/ || $6 !~ /^[01][01][01][01]$/)
        fail("bad endpoint " e)
    if ($7 !~ /^[01]$/ || $8 !~ /^[01]$/ || $9 !~ /^[01]$/ || (!$7 && ($8 || $9)))
        fail("bad flags " e)
    if ($4 == "0_H" || $4 == "0_D") {
        if ($5 != $6) fail("moving stay " e)
    } else {
        if ($4 !~ /^[+-][1234]$/) fail("bad token " e)
        axis = 5 - substr($4, 2)
        for (i = 1; i <= 4; i++)
            if ((substr($5,i,1) != substr($6,i,1)) != (i == axis))
                fail("wrong axis " e)
    }
    cut[e] = $1 + 0
    parent[e] = "#" $3
    src[e] = $5
    dst[e] = $6
    token[e] = $4
    if (cut[e] > horizon) horizon = cut[e]
    count[cut[e],$5,$6]++
}
END {
    if (bad) exit 1
    if (!horizon || depth >= horizon) fail("no next cut")
    for (e in cut) {
        p = parent[e]
        if (cut[e] == 1) {
            if (p != "#0" || ++roots != 1) fail("bad root " e)
        } else if (!(p in cut) || cut[p] + 1 != cut[e] || dst[p] != src[e])
            fail("broken ancestry " e)
        k = cut[e]
        a = src[e]
        b = dst[e]
        if (a == b || !((k,b,a) in count)) continue
        if (k > latest || (k == latest && (a "," b) < (u "," v))) {
            latest = k
            u = a
            v = b
        }
    }
    if (!latest) fail("no reciprocal pair")
    for (e in cut) {
        if (cut[e] == latest) {
            total++
            row += (src[e] == u)
            hinge += (token[e] == "0_H")
            dwell += (token[e] == "0_D")
        }
        # Trace every terminal occurrence individually back to its next edge.
        if (cut[e] != depth + 1 && cut[e] != horizon) continue
        edge = e
        while (cut[edge] > depth + 1) edge = parent[edge]
        path = src[edge]
        for (p = parent[edge]; p != "#0"; p = parent[p]) path = src[p] "," path
        key = path OFS dst[edge]
        if (cut[e] == depth + 1) direct[key]++
        if (cut[e] == horizon) terminal[key]++
    }
    stays = count[latest,u,u] + 0
    print "pair", latest, u, v
    print "fact", "kernelCut", latest
    print "fact", "kernelForward", count[latest,u,v]
    print "fact", "kernelReverse", count[latest,v,u]
    print "fact", "kernelRow", row
    print "fact", "kernelStays", stays
    print "fact", "kernelDepartures", row - stays
    print "fact", "kernelTotal", total
    print "fact", "kernelHinges", hinge
    print "fact", "kernelDwells", dwell
    print "fact", "kernelTraversals", total - hinge - dwell
    for (key in direct) print "history", key, direct[key], terminal[key] + 0
}
