# Reads the execution log of qemu-arm (one line per instruction, the symbol
# last) and prints, per measured function, the fewest, the mean and the most
# instructions between two marks, less the cost of the empty `baseline`.
#
# A call starts when control comes back from `mark` into a measured function
# and ends at the next entry of `mark`.
{
    symbol = $NF
    if (symbol == "mark") {
        if (current != "" && !in_mark && !left) {
            calls[current]++
            total[current] += n
            if (!(current in least) || n < least[current]) least[current] = n
            if (n > most[current]) most[current] = n
            if (!(current in seen)) { seen[current] = 1; order[++count] = current }
        }
        in_mark = 1
        left = 0
        n = 0
        next
    }
    # Back in the caller of the measured functions: what follows the last
    # mark of one is its return, not a call.
    if (symbol == "_start" || symbol ~ /(insn_count|speed)3run$/) left = 1
    if (in_mark) {
        # The first instruction after a mark names the measured function.
        current = symbol
        in_mark = 0
    }
    n++
}
END {
    if (!("baseline" in calls)) { print "count.awk: no baseline in the log" > "/dev/stderr"; exit 1 }
    base = total["baseline"] / calls["baseline"]
    printf "%-20s %8s %8s %8s\n", "operation", "least", "mean", "most"
    for (i = 1; i <= count; i++) {
        name = order[i]
        # The last mark of a function is followed by its return: not a call.
        if (name == "baseline" || calls[name] < 2) continue
        printf "%-20s %8d %8d %8d\n", name, least[name] - base, total[name] / calls[name] - base, most[name] - base
    }
}
