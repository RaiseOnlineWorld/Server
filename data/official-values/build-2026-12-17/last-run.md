# Measured chances of the lists of client build 2026-12-17: the last run

Written by `tools/drop-list-chances/generate.py`; never edited by hand. Migration: `migrations/build-2026-12-17/content/9002_measured_list_chances.sql`. All chances without premium.

## Per monster

| Monster | Kills | Behind the level gate | Boxes | Boxes with items | Gold (boxes, min / mean / max) | Items seen | Entries | Measured | Seen once | Not seen |
|---|---:|---:|---:|---:|---|---:|---:|---:|---:|---:|
| 40001 | 8 | 40 | 8 | 2 | 8: 574 / 670.0 / 781 | 2 | 6 | 0 | 2 | 4 |
| 52001 | 36 | 0 | 33 | 12 | 33: 12 / 15.5 / 18 | 3 | 2 | 2 | 0 | 0 |
| 52002 | 84 | 0 | 74 | 23 | 74: 16 / 23.7 / 39 | 7 | 3 | 2 | 0 | 1 |
| 52003 | 25 | 0 | 25 | 6 | 25: 18 / 29.5 / 39 | 4 | 3 | 3 | 0 | 0 |
| 52004 | 19 | 0 | 19 | 7 | 19: 41 / 53.2 / 61 | 6 | 3 | 3 | 0 | 0 |
| 52006 | 38 | 0 | 36 | 9 | 36: 54 / 71.6 / 86 | 7 | 3 | 3 | 0 | 0 |
| 52008 | 13 | 0 | 13 | 5 | 13: 91 / 112.5 / 135 | 3 | 3 | 3 | 0 | 0 |
| 52009 | 22 | 0 | 22 | 10 | 22: 127 / 154.0 / 180 | 3 | 3 | 3 | 0 | 0 |
| 52010 | 2 | 0 | 2 | 1 | 2: 192 / 198.5 / 205 | 1 | 5 | 3 | 0 | 2 |
| 52011 | 10 | 8 | 10 | 3 | 10: 153 / 188.7 / 212 | 4 | 4 | 3 | 0 | 1 |
| 52012 | 6 | 10 | 6 | 0 | 6: 199 / 220.5 / 246 | 0 | 5 | 2 | 0 | 3 |
| 52013 | 0 | 10 | 0 | 0 | none | 0 | 5 | 0 | 0 | 0 |
| 52014 | 0 | 6 | 0 | 0 | none | 0 | 4 | 0 | 0 | 0 |
| 52015 | 3 | 5 | 3 | 0 | 3: 232 / 265.3 / 284 | 0 | 3 | 1 | 0 | 2 |
| 52021 | 6 | 0 | 6 | 2 | 6: 133 / 152.8 / 183 | 2 | 3 | 3 | 0 | 0 |
| 52022 | 21 | 0 | 21 | 4 | 21: 118 / 141.2 / 176 | 3 | 3 | 3 | 0 | 0 |
| 52023 | 13 | 0 | 13 | 6 | 13: 135 / 154.2 / 176 | 5 | 3 | 3 | 0 | 0 |
| 62002 | 1 | 0 | 1 | 1 | none | 2 | 7 | 0 | 1 | 6 |

## Overall

| What | Count |
|---|---:|
| list entries of the build | 3189 |
| pool rows of the build | 2937 |
| monsters with a kill | 16 of 753 with a list |
| own kills / looted boxes | 307 / 292 |
| entries of the monsters with a kill | 68 |
| of these measured (good / rough) | 14 / 23 |
| of these written | 22 |
| kept by a decision with a source | 15 |
| seen once / not seen | 3 / 19 |
| entries of the build never killed | 3121 |
| groups that fired / members with a find | 4 / 29 |
| member weights written (whole groups) | 2 |
| items seen that no entry of the monster gives | 0 |

## Per list entry

| Monster | Slot | Entry id | Gives | Boxes counted | Found | Pooled (boxes, found) | Measured | Interval | Confidence | Written | Warning |
|---|---:|---:|---|---:|---:|---|---:|---|---|---|---|
| 40001 | 1 | 363 | group 5 | 8 | 1 |  | 10.42 % | 1.87 % to 39.24 % | only seen | no: only seen |  |
| 40001 | 2 | 364 | group 4 | 8 | 0 |  |  | 0 % to 27.03 % | not seen | no: not seen |  |
| 40001 | 3 | 365 | item 607500000 | 8 | 1 |  | 10.42 % | 1.87 % to 39.24 % | only seen | no: only seen |  |
| 40001 | 4 | 366 | group 67002 | 8 | 0 | 14, 0 |  | 0 % to 17.94 % | not seen | no: not seen |  |
| 40001 | 5 | 368 | item 379205000 | 8 | 0 |  |  | 0 % to 27.03 % | not seen | no: not seen |  |
| 40001 | 6 | 369 | group 9001 | 8 | 0 | 26, 0 |  | 0 % to 10.73 % | not seen | no: not seen |  |
| 52001 | 1 | 2928 | group 1 | 33 | 2 | 187, 19 | 8.47 % | 5.50 % to 12.77 % | rough | yes |  |
| 52001 | 2 | 2929 | item 614200000 | 33 | 10 | 283, 56 | 16.49 % | 12.97 % to 20.68 % | good | no: decided 1500 (K243 (3): Aarvad Essence 15 % for every monster that drops it, the server's own table of the Spider) |  |
| 52002 | 1 | 2925 | group 1 | 74 | 6 | 187, 19 | 8.47 % | 5.50 % to 12.77 % | rough | yes |  |
| 52002 | 2 | 2926 | item 614200000 | 74 | 17 | 283, 56 | 16.49 % | 12.97 % to 20.68 % | good | no: decided 1500 (K243 (3): Aarvad Essence 15 % for every monster that drops it, the server's own table of the Spider) |  |
| 52002 | 3 | 2927 | group 67001 | 74 | 0 |  |  | 0 % to 4.11 % | not seen | no: not seen |  |
| 52003 | 1 | 2922 | group 1 | 25 | 3 | 187, 19 | 8.47 % | 5.50 % to 12.77 % | rough | yes |  |
| 52003 | 2 | 2923 | item 614200000 | 25 | 3 | 283, 56 | 16.49 % | 12.97 % to 20.68 % | good | no: decided 1500 (K243 (3): Aarvad Essence 15 % for every monster that drops it, the server's own table of the Spider) |  |
| 52003 | 3 | 2924 | group 67001 | 25 | 0 | 241, 13 | 4.50 % | 2.65 % to 7.51 % | rough | yes |  |
| 52004 | 1 | 2919 | group 1 | 19 | 4 | 187, 19 | 8.47 % | 5.50 % to 12.77 % | rough | yes |  |
| 52004 | 2 | 2920 | item 614200000 | 19 | 4 | 283, 56 | 16.49 % | 12.97 % to 20.68 % | good | no: decided 1500 (K243 (3): Aarvad Essence 15 % for every monster that drops it, the server's own table of the Spider) |  |
| 52004 | 3 | 2921 | group 67001 | 19 | 1 | 241, 13 | 4.50 % | 2.65 % to 7.51 % | rough | yes |  |
| 52006 | 1 | 2913 | group 1 | 36 | 4 | 187, 19 | 8.47 % | 5.50 % to 12.77 % | rough | yes |  |
| 52006 | 2 | 2914 | item 614200000 | 36 | 3 | 283, 56 | 16.49 % | 12.97 % to 20.68 % | good | no: decided 1500 (K243 (3): Aarvad Essence 15 % for every monster that drops it, the server's own table of the Spider) |  |
| 52006 | 3 | 2915 | group 67001 | 36 | 2 | 241, 13 | 4.50 % | 2.65 % to 7.51 % | rough | yes |  |
| 52008 | 1 | 2907 | group 2 | 13 | 1 | 93, 8 | 7.17 % | 3.69 % to 13.39 % | rough | yes |  |
| 52008 | 2 | 2908 | item 614200000 | 13 | 4 | 283, 56 | 16.49 % | 12.97 % to 20.68 % | good | no: decided 1500 (K243 (3): Aarvad Essence 15 % for every monster that drops it, the server's own table of the Spider) |  |
| 52008 | 3 | 2909 | group 67001 | 13 | 1 | 241, 13 | 4.50 % | 2.65 % to 7.51 % | rough | yes |  |
| 52009 | 1 | 2904 | group 2 | 22 | 1 | 93, 8 | 7.17 % | 3.69 % to 13.39 % | rough | yes |  |
| 52009 | 2 | 2905 | item 614200000 | 22 | 8 | 283, 56 | 16.49 % | 12.97 % to 20.68 % | good | no: decided 1500 (K243 (3): Aarvad Essence 15 % for every monster that drops it, the server's own table of the Spider) |  |
| 52009 | 3 | 2906 | group 67001 | 22 | 3 | 241, 13 | 4.50 % | 2.65 % to 7.51 % | rough | yes |  |
| 52010 | 1 | 2899 | group 2 | 2 | 0 | 93, 8 | 7.17 % | 3.69 % to 13.39 % | rough | yes |  |
| 52010 | 2 | 2900 | item 614200000 | 2 | 1 | 283, 56 | 16.49 % | 12.97 % to 20.68 % | good | no: decided 1500 (K243 (3): Aarvad Essence 15 % for every monster that drops it, the server's own table of the Spider) |  |
| 52010 | 3 | 2901 | group 67001 | 2 | 0 | 241, 13 | 4.50 % | 2.65 % to 7.51 % | rough | yes |  |
| 52010 | 4 | 2902 | group 8001 | 2 | 0 | 5, 0 |  | 0 % to 36.21 % | not seen | no: not seen |  |
| 52010 | 5 | 2903 | group 9001 | 2 | 0 | 26, 0 |  | 0 % to 10.73 % | not seen | no: not seen |  |
| 52011 | 1 | 2895 | group 2 | 10 | 2 | 93, 8 | 7.17 % | 3.69 % to 13.39 % | rough | yes |  |
| 52011 | 2 | 2896 | item 614200000 | 10 | 1 | 283, 56 | 16.49 % | 12.97 % to 20.68 % | good | no: decided 1500 (K243 (3): Aarvad Essence 15 % for every monster that drops it, the server's own table of the Spider) |  |
| 52011 | 3 | 2897 | group 67001 | 10 | 1 | 241, 13 | 4.50 % | 2.65 % to 7.51 % | rough | yes |  |
| 52011 | 4 | 2898 | group 9001 | 10 | 0 | 26, 0 |  | 0 % to 10.73 % | not seen | no: not seen |  |
| 52012 | 1 | 2890 | group 2 | 6 | 0 | 93, 8 | 7.17 % | 3.69 % to 13.39 % | rough | yes |  |
| 52012 | 2 | 2891 | item 614200000 | 6 | 0 | 283, 56 | 16.49 % | 12.97 % to 20.68 % | good | no: decided 1500 (K243 (3): Aarvad Essence 15 % for every monster that drops it, the server's own table of the Spider) |  |
| 52012 | 3 | 2892 | group 67002 | 6 | 0 | 14, 0 |  | 0 % to 17.94 % | not seen | no: not seen |  |
| 52012 | 4 | 2893 | item 379221000 | 6 | 0 |  |  | 0 % to 32.53 % | not seen | no: not seen |  |
| 52012 | 5 | 2894 | group 9001 | 6 | 0 | 26, 0 |  | 0 % to 10.73 % | not seen | no: not seen |  |
| 52015 | 1 | 2877 | group 3 | 3 | 0 |  |  | 0 % to 46.79 % | not seen | no: not seen |  |
| 52015 | 2 | 2878 | item 614200000 | 3 | 0 | 283, 56 | 16.49 % | 12.97 % to 20.68 % | good | no: decided 1500 (K243 (3): Aarvad Essence 15 % for every monster that drops it, the server's own table of the Spider) |  |
| 52015 | 3 | 2880 | group 8001 | 3 | 0 | 5, 0 |  | 0 % to 36.21 % | not seen | no: not seen |  |
| 52021 | 1 | 2846 | group 2 | 6 | 1 | 93, 8 | 7.17 % | 3.69 % to 13.39 % | rough | yes |  |
| 52021 | 2 | 2847 | item 614200000 | 6 | 0 | 283, 56 | 16.49 % | 12.97 % to 20.68 % | good | no: decided 1500 (K243 (3): Aarvad Essence 15 % for every monster that drops it, the server's own table of the Spider) |  |
| 52021 | 3 | 2848 | group 67001 | 6 | 2 |  | 27.78 % | 8.06 % to 58.33 % | rough | no: decided 450 (potion group 67001 over 11 monsters: 13 of 241 looted boxes, without premium 4.5 % (2.65 to 7.51 %)) |  |
| 52022 | 1 | 2930 | group 2 | 21 | 0 | 93, 8 | 7.17 % | 3.69 % to 13.39 % | rough | yes |  |
| 52022 | 2 | 2931 | item 614200000 | 21 | 2 | 283, 56 | 16.49 % | 12.97 % to 20.68 % | good | no: decided 1500 (K243 (3): Aarvad Essence 15 % for every monster that drops it, the server's own table of the Spider) |  |
| 52022 | 3 | 2932 | group 67001 | 21 | 2 | 241, 13 | 4.50 % | 2.65 % to 7.51 % | rough | yes |  |
| 52023 | 1 | 2933 | group 2 | 13 | 3 | 93, 8 | 7.17 % | 3.69 % to 13.39 % | rough | yes |  |
| 52023 | 2 | 2934 | item 614200000 | 13 | 3 | 283, 56 | 16.49 % | 12.97 % to 20.68 % | good | no: decided 1500 (K243 (3): Aarvad Essence 15 % for every monster that drops it, the server's own table of the Spider) |  |
| 52023 | 3 | 2935 | group 67001 | 13 | 1 | 241, 13 | 4.50 % | 2.65 % to 7.51 % | rough | yes |  |
| 62002 | 1 | 24 | item 650005220 | 1 | 0 |  |  | 0 % to 66.12 % | not seen | no: not seen | 1 box(es) held an item another entry of this monster gives too |
| 62002 | 2 | 25 | item 650005220 | 1 | 0 |  |  | 0 % to 66.12 % | not seen | no: not seen | 1 box(es) held an item another entry of this monster gives too |
| 62002 | 3 | 26 | item 810470000 | 1 | 0 |  |  | 0 % to 66.12 % | not seen | no: not seen |  |
| 62002 | 4 | 27 | item 650012040 | 1 | 0 |  |  | 0 % to 66.12 % | not seen | no: not seen |  |
| 62002 | 5 | 28 | item 650005040 | 1 | 0 |  |  | 0 % to 66.12 % | not seen | no: not seen |  |
| 62002 | 6 | 29 | item 650008270 | 1 | 0 |  |  | 0 % to 66.12 % | not seen | no: not seen |  |
| 62002 | 7 | 30 | item 800655000 | 1 | 1 |  | 83.33 % | 17.21 % to 83.33 % | only seen | no: only seen |  |

## Group members with a find

| Group | Member | Item | Members | Fires | Found | Share | Interval | Confidence | Weight written |
|---:|---:|---:|---:|---:|---:|---:|---|---|---|
| 1 | 2 | 140450041 | 160 | 19 | 1 | 5.26 % | 0.94 % to 24.64 % | only seen | no: not every member measured: weights listed, not written |
| 1 | 20 | 110010041 | 160 | 19 | 1 | 5.26 % | 0.94 % to 24.64 % | only seen | no: not every member measured: weights listed, not written |
| 1 | 40 | 120110042 | 160 | 19 | 1 | 5.26 % | 0.94 % to 24.64 % | only seen | no: not every member measured: weights listed, not written |
| 1 | 53 | 130210043 | 160 | 19 | 1 | 5.26 % | 0.94 % to 24.64 % | only seen | no: not every member measured: weights listed, not written |
| 1 | 61 | 150250042 | 160 | 19 | 1 | 5.26 % | 0.94 % to 24.64 % | only seen | no: not every member measured: weights listed, not written |
| 1 | 80 | 330150073 | 160 | 19 | 1 | 5.26 % | 0.94 % to 24.64 % | only seen | no: not every member measured: weights listed, not written |
| 1 | 90 | 261002502 | 160 | 19 | 1 | 5.26 % | 0.94 % to 24.64 % | only seen | no: not every member measured: weights listed, not written |
| 1 | 91 | 261002503 | 160 | 19 | 1 | 5.26 % | 0.94 % to 24.64 % | only seen | no: not every member measured: weights listed, not written |
| 1 | 92 | 261002531 | 160 | 19 | 1 | 5.26 % | 0.94 % to 24.64 % | only seen | no: not every member measured: weights listed, not written |
| 1 | 94 | 261002533 | 160 | 19 | 1 | 5.26 % | 0.94 % to 24.64 % | only seen | no: not every member measured: weights listed, not written |
| 1 | 109 | 261005503 | 160 | 19 | 1 | 5.26 % | 0.94 % to 24.64 % | only seen | no: not every member measured: weights listed, not written |
| 1 | 110 | 261005531 | 160 | 19 | 1 | 5.26 % | 0.94 % to 24.64 % | only seen | no: not every member measured: weights listed, not written |
| 1 | 124 | 281002503 | 160 | 19 | 2 | 10.53 % | 2.94 % to 31.39 % | rough | no: not every member measured: weights listed, not written |
| 1 | 137 | 281005011 | 160 | 19 | 1 | 5.26 % | 0.94 % to 24.64 % | only seen | no: not every member measured: weights listed, not written |
| 1 | 139 | 281005013 | 160 | 19 | 1 | 5.26 % | 0.94 % to 24.64 % | only seen | no: not every member measured: weights listed, not written |
| 1 | 144 | 180310042 | 160 | 19 | 1 | 5.26 % | 0.94 % to 24.64 % | only seen | no: not every member measured: weights listed, not written |
| 1 | 146 | 180310501 | 160 | 19 | 1 | 5.26 % | 0.94 % to 24.64 % | only seen | no: not every member measured: weights listed, not written |
| 1 | 152 | 180150041 | 160 | 19 | 1 | 5.26 % | 0.94 % to 24.64 % | only seen | no: not every member measured: weights listed, not written |
| 2 | 29 | 130250042 | 135 | 8 | 1 | 12.50 % | 2.24 % to 47.09 % | only seen | no: not every member measured: weights listed, not written |
| 2 | 34 | 201002013 | 135 | 8 | 1 | 12.50 % | 2.24 % to 47.09 % | only seen | no: not every member measured: weights listed, not written |
| 2 | 44 | 241002513 | 135 | 8 | 1 | 12.50 % | 2.24 % to 47.09 % | only seen | no: not every member measured: weights listed, not written |
| 2 | 56 | 330150004 | 135 | 8 | 1 | 12.50 % | 2.24 % to 47.09 % | only seen | no: not every member measured: weights listed, not written |
| 2 | 58 | 330150014 | 135 | 8 | 1 | 12.50 % | 2.24 % to 47.09 % | only seen | no: not every member measured: weights listed, not written |
| 2 | 63 | 241003514 | 135 | 8 | 1 | 12.50 % | 2.24 % to 47.09 % | only seen | no: not every member measured: weights listed, not written |
| 2 | 69 | 201002014 | 135 | 8 | 1 | 12.50 % | 2.24 % to 47.09 % | only seen | no: not every member measured: weights listed, not written |
| 2 | 118 | 261005534 | 135 | 8 | 1 | 12.50 % | 2.24 % to 47.09 % | only seen | no: not every member measured: weights listed, not written |
| 5 | 2 | 110070041 | 77 | 1 | 1 | 100 % | 20.65 % to 100 % | only seen | no: not every member measured: weights listed, not written |
| 67001 | 1 | 389017000 | 2 | 13 | 11 | 84.62 % | 57.77 % to 95.67 % | good | 8462 |
| 67001 | 2 | 389011000 | 2 | 13 | 2 | 15.38 % | 4.33 % to 42.23 % | rough | 1538 |

## Items the boxes held that no entry of the monster gives (reported, not imported)

None.

## Hand-set chances that moved with the new list (K266 (3))

| Monster | From slot (2026-12-04) | To slot | Gives | Chance | Status | Verified on | Copy gave | Written |
|---:|---:|---:|---|---:|---|---|---:|---|
| 30001 | 4 | 3 | item 379101000 | 50 % | placeholder |  | 0 % | yes |
| 30003 | 4 | 3 | group 9002 | 50 % | placeholder |  | 0 % | yes |
| 30004 | 5 | 4 | group 9003 | 50 % | placeholder |  | 0 % | yes |
| 30005 | 4 | 3 | group 9002 | 50 % | placeholder |  | 0 % | yes |
| 30006 | 5 | 4 | group 9003 | 50 % | placeholder |  | 0 % | yes |
| 30008 | 4 | 3 | group 9003 | 50 % | placeholder |  | 0 % | yes |
| 30009 | 5 | 4 | group 9003 | 50 % | placeholder |  | 0 % | yes |
| 30011 | 6 | 5 | group 9002 | 50 % | placeholder |  | 0 % | yes |
| 30012 | 5 | 4 | group 9004 | 50 % | placeholder |  | 0 % | yes |
| 30013 | 7 | 6 | group 9004 | 50 % | placeholder |  | 0 % | yes |
| 30014 | 5 | 4 | group 9003 | 50 % | placeholder |  | 0 % | yes |
| 30015 | 4 | 3 | group 9004 | 50 % | placeholder |  | 0 % | yes |
| 30016 | 6 | 5 | group 9003 | 50 % | placeholder |  | 0 % | yes |
| 30017 | 5 | 4 | group 9003 | 50 % | placeholder |  | 0 % | yes |
| 30018 | 4 | 3 | item 379101000 | 50 % | placeholder |  | 0 % | yes |
| 30019 | 6 | 5 | group 9002 | 50 % | placeholder |  | 0 % | yes |
| 30021 | 7 | 6 | group 9004 | 50 % | placeholder |  | 0 % | yes |
| 30022 | 6 | 5 | group 9004 | 50 % | placeholder |  | 0 % | yes |
| 50036 | 4 | 3 | group 8001 | 0.30 % | observed | 2026-12-12 | 0 % | yes |
| 62002 | 7 | 7 | item 800655000 | 10 % | guessed |  | 0 % | yes |

Lost (no entry of the new list names it): none

## Most in need of more recording

Entries seen but not yet good, by the boxes still needed for an interval of +/- 25 %; then the monsters with the fewest boxes.

| Monster | Slot | Gives | Boxes counted | Found | Boxes still needed |
|---:|---:|---|---:|---:|---:|
| 52021 | 3 | group 67001 | 6 | 2 | 117 |
| 52001 | 1 | group 1 | 187 | 19 | 357 |
| 52002 | 1 | group 1 | 187 | 19 | 357 |
| 52003 | 1 | group 1 | 187 | 19 | 357 |
| 52004 | 1 | group 1 | 187 | 19 | 357 |
| 52006 | 1 | group 1 | 187 | 19 | 357 |
| 40001 | 1 | group 5 | 8 | 1 | 423 |
| 40001 | 3 | item 607500000 | 8 | 1 | 423 |
| 52008 | 1 | group 2 | 93 | 8 | 561 |
| 52009 | 1 | group 2 | 93 | 8 | 561 |
| 52010 | 1 | group 2 | 93 | 8 | 561 |
| 52011 | 1 | group 2 | 93 | 8 | 561 |
| 52012 | 1 | group 2 | 93 | 8 | 561 |
| 52021 | 1 | group 2 | 93 | 8 | 561 |
| 52022 | 1 | group 2 | 93 | 8 | 561 |
| 52023 | 1 | group 2 | 93 | 8 | 561 |
| 52003 | 3 | group 67001 | 241 | 13 | 837 |
| 52004 | 3 | group 67001 | 241 | 13 | 837 |
| 52006 | 3 | group 67001 | 241 | 13 | 837 |
| 52008 | 3 | group 67001 | 241 | 13 | 837 |
| 52009 | 3 | group 67001 | 241 | 13 | 837 |
| 52010 | 3 | group 67001 | 241 | 13 | 837 |
| 52011 | 3 | group 67001 | 241 | 13 | 837 |
| 52022 | 3 | group 67001 | 241 | 13 | 837 |
| 52023 | 3 | group 67001 | 241 | 13 | 837 |
