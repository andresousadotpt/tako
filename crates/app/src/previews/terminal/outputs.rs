pub const TESTS: &str = "\
\u{1b}[1;36msync-service\u{1b}[0m \u{1b}[35mtako/retry\u{1b}[0m % pnpm test sync\r\n\
\r\n\
\u{1b}[1;7;36m RUN \u{1b}[0m  \u{1b}[90mv3.2.4  ~/dev/sync-service\u{1b}[0m\r\n\
\r\n\
\u{20}\u{1b}[32m✓\u{1b}[0m src/sync/client.test.ts \u{1b}[90m(9 tests)\u{1b}[0m \u{1b}[33m412ms\u{1b}[0m\r\n\
\u{20}\u{1b}[32m✓\u{1b}[0m src/sync/queue.test.ts \u{1b}[90m(6 tests)\u{1b}[0m \u{1b}[32m88ms\u{1b}[0m\r\n\
\u{20}\u{1b}[32m✓\u{1b}[0m src/lib/net.test.ts \u{1b}[90m(5 tests | \u{1b}[33m1 skipped\u{1b}[90m)\u{1b}[0m \u{1b}[33m1.2s\u{1b}[0m\r\n\
\r\n\
\u{1b}[90m Test Files  \u{1b}[1;32m3 passed\u{1b}[0m\u{1b}[90m (3)\u{1b}[0m\r\n\
\u{1b}[90m      Tests  \u{1b}[1;32m19 passed\u{1b}[0m | \u{1b}[33m1 skipped\u{1b}[0m\u{1b}[90m (20)\u{1b}[0m\r\n\
\u{1b}[90m   Duration  \u{1b}[0m2.14s\r\n\
\r\n\
\u{1b}[1;36msync-service\u{1b}[0m \u{1b}[35mtako/retry\u{1b}[0m % git status -s\r\n\
\u{20}\u{1b}[31mM\u{1b}[0m src/lib/net.ts\r\n\
\u{1b}[32mA\u{1b}[0m  src/lib/net.test.ts\r\n\
\u{1b}[31m??\u{1b}[0m notes.txt\r\n\
\u{1b}[1;36msync-service\u{1b}[0m \u{1b}[35mtako/retry\u{1b}[0m % ";

pub const COLORS: &str = "\
\u{1b}[30mblack       \u{1b}[1mbold\u{1b}[0m      \u{1b}[90mbright black      \u{1b}[1mbold\u{1b}[0m\r\n\
\u{1b}[31mred         \u{1b}[1mbold\u{1b}[0m      \u{1b}[91mbright red        \u{1b}[1mbold\u{1b}[0m\r\n\
\u{1b}[32mgreen       \u{1b}[1mbold\u{1b}[0m      \u{1b}[92mbright green      \u{1b}[1mbold\u{1b}[0m\r\n\
\u{1b}[33myellow      \u{1b}[1mbold\u{1b}[0m      \u{1b}[93mbright yellow     \u{1b}[1mbold\u{1b}[0m\r\n\
\u{1b}[34mblue        \u{1b}[1mbold\u{1b}[0m      \u{1b}[94mbright blue       \u{1b}[1mbold\u{1b}[0m\r\n\
\u{1b}[35mmagenta     \u{1b}[1mbold\u{1b}[0m      \u{1b}[95mbright magenta    \u{1b}[1mbold\u{1b}[0m\r\n\
\u{1b}[36mcyan        \u{1b}[1mbold\u{1b}[0m      \u{1b}[96mbright cyan       \u{1b}[1mbold\u{1b}[0m\r\n\
\u{1b}[37mwhite       \u{1b}[1mbold\u{1b}[0m      \u{1b}[97mbright white      \u{1b}[1mbold\u{1b}[0m\r\n\
\r\n\
\u{1b}[1mbold\u{1b}[0m   \u{1b}[3mitalic\u{1b}[0m   \u{1b}[4munderline\u{1b}[0m   \u{1b}[1;31mbold red\u{1b}[0m   \u{1b}[2mdim\u{1b}[0m      \u{1b}[7m reverse \u{1b}[0m\r\n\
\r\n\
│ ├──┤ ┌─┐ ╭─╮ █▓▒░ ─────\r\n\
漢字 かな 한글 é ñ 🐙 👩‍💻 ok\r\n\
\r\n\
\u{1b}[1;36msync-service\u{1b}[0m \u{1b}[35mtako/retry\u{1b}[0m % git log\u{1b}[6 q";

pub const LOG: &str = "\
\u{1b}[90m12:04:00\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1000 \u{1b}[32m200\u{1b}[0m \u{1b}[90m28ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:01\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1001 \u{1b}[32m200\u{1b}[0m \u{1b}[90m29ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:02\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1002 \u{1b}[32m200\u{1b}[0m \u{1b}[90m30ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:03\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1003 \u{1b}[32m200\u{1b}[0m \u{1b}[90m31ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:04\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1004 \u{1b}[32m200\u{1b}[0m \u{1b}[90m32ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:05\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1005 \u{1b}[32m200\u{1b}[0m \u{1b}[90m28ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:06\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1006 \u{1b}[32m200\u{1b}[0m \u{1b}[90m29ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:07\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1007 \u{1b}[32m200\u{1b}[0m \u{1b}[90m30ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:08\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1008 \u{1b}[32m200\u{1b}[0m \u{1b}[90m31ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:09\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1009 \u{1b}[32m200\u{1b}[0m \u{1b}[90m32ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:10\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1010 \u{1b}[32m200\u{1b}[0m \u{1b}[90m28ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:11\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1011 \u{1b}[32m200\u{1b}[0m \u{1b}[90m29ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:12\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1012 \u{1b}[32m200\u{1b}[0m \u{1b}[90m30ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:13\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1013 \u{1b}[32m200\u{1b}[0m \u{1b}[90m31ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:14\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1014 \u{1b}[32m200\u{1b}[0m \u{1b}[90m32ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:15\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1015 \u{1b}[32m200\u{1b}[0m \u{1b}[90m28ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:16\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1016 \u{1b}[32m200\u{1b}[0m \u{1b}[90m29ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:17\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1017 \u{1b}[32m200\u{1b}[0m \u{1b}[90m30ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:18\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1018 \u{1b}[32m200\u{1b}[0m \u{1b}[90m31ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:19\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1019 \u{1b}[32m200\u{1b}[0m \u{1b}[90m32ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:20\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1020 \u{1b}[32m200\u{1b}[0m \u{1b}[90m28ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:21\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1021 \u{1b}[32m200\u{1b}[0m \u{1b}[90m29ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:22\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1022 \u{1b}[32m200\u{1b}[0m \u{1b}[90m30ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:23\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1023 \u{1b}[32m200\u{1b}[0m \u{1b}[90m31ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:24\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1024 \u{1b}[32m200\u{1b}[0m \u{1b}[90m32ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:25\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1025 \u{1b}[32m200\u{1b}[0m \u{1b}[90m28ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:26\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1026 \u{1b}[32m200\u{1b}[0m \u{1b}[90m29ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:27\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1027 \u{1b}[32m200\u{1b}[0m \u{1b}[90m30ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:28\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1028 \u{1b}[32m200\u{1b}[0m \u{1b}[90m31ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:29\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1029 \u{1b}[32m200\u{1b}[0m \u{1b}[90m32ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:30\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1030 \u{1b}[32m200\u{1b}[0m \u{1b}[90m28ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:31\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1031 \u{1b}[32m200\u{1b}[0m \u{1b}[90m29ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:32\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1032 \u{1b}[32m200\u{1b}[0m \u{1b}[90m30ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:33\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1033 \u{1b}[32m200\u{1b}[0m \u{1b}[90m31ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:34\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1034 \u{1b}[32m200\u{1b}[0m \u{1b}[90m32ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:35\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1035 \u{1b}[32m200\u{1b}[0m \u{1b}[90m28ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:36\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1036 \u{1b}[32m200\u{1b}[0m \u{1b}[90m29ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:37\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1037 \u{1b}[32m200\u{1b}[0m \u{1b}[90m30ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:38\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1038 \u{1b}[32m200\u{1b}[0m \u{1b}[90m31ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:39\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1039 \u{1b}[32m200\u{1b}[0m \u{1b}[90m32ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:40\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1040 \u{1b}[32m200\u{1b}[0m \u{1b}[90m28ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:41\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1041 \u{1b}[32m200\u{1b}[0m \u{1b}[90m29ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:42\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1042 \u{1b}[32m200\u{1b}[0m \u{1b}[90m30ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:43\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1043 \u{1b}[32m200\u{1b}[0m \u{1b}[90m31ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:44\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1044 \u{1b}[32m200\u{1b}[0m \u{1b}[90m32ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:45\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1045 \u{1b}[32m200\u{1b}[0m \u{1b}[90m28ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:46\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1046 \u{1b}[32m200\u{1b}[0m \u{1b}[90m29ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:47\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1047 \u{1b}[32m200\u{1b}[0m \u{1b}[90m30ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:48\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1048 \u{1b}[32m200\u{1b}[0m \u{1b}[90m31ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:49\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1049 \u{1b}[32m200\u{1b}[0m \u{1b}[90m32ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:50\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1050 \u{1b}[32m200\u{1b}[0m \u{1b}[90m28ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:51\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1051 \u{1b}[32m200\u{1b}[0m \u{1b}[90m29ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:52\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1052 \u{1b}[32m200\u{1b}[0m \u{1b}[90m30ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:53\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1053 \u{1b}[32m200\u{1b}[0m \u{1b}[90m31ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:54\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1054 \u{1b}[32m200\u{1b}[0m \u{1b}[90m32ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:55\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1055 \u{1b}[32m200\u{1b}[0m \u{1b}[90m28ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:56\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1056 \u{1b}[32m200\u{1b}[0m \u{1b}[90m29ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:57\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1057 \u{1b}[32m200\u{1b}[0m \u{1b}[90m30ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:58\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1058 \u{1b}[32m200\u{1b}[0m \u{1b}[90m31ms\u{1b}[0m\r\n\
\u{1b}[90m12:04:59\u{1b}[0m  \u{1b}[32mGET\u{1b}[0m /sync/changes?cursor=1059 \u{1b}[32m200\u{1b}[0m \u{1b}[90m32ms\u{1b}[0m";

pub const PORT_IN_USE: &str = "\
\u{1b}[1;36mweb\u{1b}[0m \u{1b}[35mtako/retry\u{1b}[0m % exec npm run dev\r\n\
\r\n\
\u{1b}[90m>\u{1b}[0m web@1.4.0 dev\r\n\
\u{1b}[90m>\u{1b}[0m vite\r\n\
\r\n\
\u{1b}[1;31merror when starting dev server:\u{1b}[0m\r\n\
\u{1b}[31mError: Port 5173 is already in use\u{1b}[0m\r\n\
\u{1b}[90m    at Server.onError (vite/dist/node/server.js:812:18)\u{1b}[0m";

pub const DEV_SERVER: &str = "\
\u{20} \u{1b}[1;32mVITE\u{1b}[0m\u{1b}[32m v7.1.2\u{1b}[0m  ready in 412 ms\r\n\
\r\n\
\u{20} \u{1b}[32m➜\u{1b}[0m  \u{1b}[1mLocal:\u{1b}[0m   \u{1b}[36mhttp://localhost:5173/\u{1b}[0m\r\n\
\r\n\
\u{1b}[90m12:05:02\u{1b}[0m \u{1b}[1;36m[vite]\u{1b}[0m \u{1b}[32mhmr update\u{1b}[0m /src/SyncBanner.tsx\r\n\
";

pub const PULL_REQUEST: &str = "\
\u{1b}[1;36msync-service\u{1b}[0m \u{1b}[35mtako/retry\u{1b}[0m % gh pr create\r\n\
\r\n\
\u{1b}[90mCreating pull request for \u{1b}[36mtako/retry\u{1b}[90m into \u{1b}[36mmain\u{1b}[0m\r\n\
\r\n\
Opened \u{1b}]8;;https://github.com/example/sync-service/pull/218\u{1b}\\pull request 218\u{1b}]8;;\u{1b}\\\r\n\
\r\n\
\u{1b}[1;36msync-service\u{1b}[0m \u{1b}[35mtako/retry\u{1b}[0m % ";

pub const FILE_LINK: &str = "\
\u{1b}[1;36msync-service\u{1b}[0m \u{1b}[35mtako/retry\u{1b}[0m % cat report.txt\r\n\
See \u{1b}]8;;file:///Applications/Example.app\u{1b}\\the full report\u{1b}]8;;\u{1b}\\\r\n\
\u{1b}[1;36msync-service\u{1b}[0m \u{1b}[35mtako/retry\u{1b}[0m % ";

pub const MAIL_LINK: &str = "\
\u{1b}[1;36msync-service\u{1b}[0m \u{1b}[35mtako/retry\u{1b}[0m % cat report.txt\r\n\
Ask \u{1b}]8;;mailto:reports@example.com\u{1b}\\the report team\u{1b}]8;;\u{1b}\\\r\n\
\u{1b}[1;36msync-service\u{1b}[0m \u{1b}[35mtako/retry\u{1b}[0m % ";

pub const COMMIT_MESSAGE: &str = "\
\u{1b}[1;36msync-service\u{1b}[0m \u{1b}[35mtako/retry\u{1b}[0m % git commit -m \"";

pub const LONG_COMMIT_MESSAGE: &str = "\
\u{1b}[1;36msync-service\u{1b}[0m \u{1b}[35mtako/retry\u{1b}[0m % \
git commit -m \"Add retry with backoff to sync, ";

pub const FIVE_LINES_COPIED: &str = "\u{1b}]52;c;YQpiCmMKZAplCg==\u{7}";

pub const VIM: &str = "\
\u{1b}[?1049h\u{1b}[90m  1 \u{1b}[34mexport async function\u{1b}[0m withRetry<T>(\r\n\
\u{1b}[90m  2 \u{1b}[0m  fn: () => Promise<T>,\r\n\
\u{1b}[90m  3 \u{1b}[0m  tries = 3,\r\n\
\u{1b}[90m  4 \u{1b}[0m): Promise<T> {\r\n\
\u{1b}[90m  5 \u{1b}[34m  for\u{1b}[0m (let i = 0; i < tries; i++) {\r\n\
\u{1b}[34m~\r\n~\r\n~\u{1b}[0m\r\n\
5 lines yanked\u{1b}[1;5H";

pub const ENDED_CLI: &str = "\x1b[90m> Add retry with backoff to the sync client.\x1b[0m\r\n\r\n\x1b[90m\u{25cf} push() retries 3 times now. 14 tests pass.\x1b[0m\r\n";
