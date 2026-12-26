# Compares what players own now with what they owned at the last check, and the difference with the
# economy log (scripts/db/economy-check.sh). Works with every awk; two files, the older first.
#
# Lines: have|<kind>|<key>|<sum>   what is owned: gold per character, bank and cash per account, pieces per item
#        new|<kind>|<key>|<sum>    the log rows above the OLD file's boundary (only in the new file)
#        tail|<kind>|<key>|<sum>   the log rows above this file's own boundary that it saw
#        end|<boundary>            the last line; without it the file is not complete
#
# Rows are numbered before they are committed, so a row below the newest number may appear later. The
# boundary therefore lies far below the newest row, and what was seen above it (`tail`) is taken off.
#
# Prints a line <kind> <key> <difference> for everything the log does not explain. Exit code 2: a file is
# not complete.
BEGIN { FS = "|" }
NR == FNR {
    if ($1 == "have") was[$2 SUBSEP $3] = $4
    else if ($1 == "tail") seen[$2 SUBSEP $3] = $4
    else if ($1 == "end") old_complete = 1
    next
}
$1 == "have" { is[$2 SUBSEP $3] = $4; next }
$1 == "new" { logged[$2 SUBSEP $3] = $4; next }
$1 == "end" { new_complete = 1 }
END {
    if (!old_complete || !new_complete) exit 2
    for (id in is) {
        split(id, part, SUBSEP)
        if (!(id in was)) {
            # A character or account of after the last check begins with its start values, which no row
            # names. An item kind begins at nothing.
            if (part[1] != "item") continue
            was[id] = 0
        }
        off = (is[id] - was[id]) - (logged[id] - seen[id])
        # Items are used up and destroyed without a row, so fewer of them prove nothing.
        if (part[1] == "item" && off < 0) continue
        if (off != 0) printf "%s %s %.0f\n", part[1], part[2], off
    }
}
