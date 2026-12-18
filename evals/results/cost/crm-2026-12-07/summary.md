| | Seconds | Model calls | Fresh input | Cached input | Output | Cost | Peak memory | Mean CPU |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| The engine | 223 | 12 | 218,878 | 506,368 | 15,561 | $3.47 | 1,668 MB | 9% |
| One HTML file | 452 | 1 | 24,351 | 552,320 | 27,832 | $2.19 | 953 MB | 2% |
| React + Vite | 987 | 1 | 21,392 | 1,097,856 | 64,954 | $4.56 | 984 MB | 0% |
| Python (standard library) | 629 | 1 | 22,286 | 872,960 | 38,870 | $3.04 | 791 MB | 1% |

Prices per million tokens: $10.0 fresh input, $1.0 cached input, $50.0 output. Mean CPU is of one core (100% is one core busy). One run each, one at a time.
