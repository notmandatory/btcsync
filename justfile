set quiet := true
default_wallet := 'test'
default_private := 'false'
default_testdata := 'test_data'

# list of recipes
default:
  echo default_wallet = {{default_wallet}}
  echo default_private = {{default_private}}
  echo
  just --list

# format the project code
[group('dev')]
fmt:
    cargo +nightly fmt

# build the project (ignoring dead code for now)
[group('dev')]
build: fmt
    RUSTFLAGS="-A dead_code" cargo build --all-features --all-targets


# lint the project (ignoring dead code for now)
[group('dev')]
clippy: fmt
    RUSTFLAGS="-A dead_code" cargo clippy --all-features --all-targets

# test the project
[group('dev')]
test:
    RUSTFLAGS="-A dead_code" cargo test

# start regtest and nostr daemons
[group('dev')]
start: start-regtest start-nostr

# stop regtest and nostr daemons
[group('dev')]
stop: stop-regtest stop-nostr

# clean app and nostr daemons data
[group('dev')]
clean: clean-app clean-nostr

# start regtest bitcoind in default test data directory
[group('regtest')]
start-regtest:
    mkdir -p {{default_testdata}}/bitcoind; bitcoind -datadir={{default_testdata}}/bitcoind -regtest -server -fallbackfee=0.0002 -rpcallowip=0.0.0.0/0 -rpcbind=0.0.0.0 -blockfilterindex=1 -peerblockfilters=1 -daemon
    @echo "Regtest bitcoind process started with PID: $(cat {{default_testdata}}/bitcoind/regtest/bitcoind.pid)"

# stop regtest bitcoind
[group('regtest')]
stop-regtest:
    #!/bin/bash
    if [ -f "{{default_testdata}}/bitcoind/regtest/bitcoind.pid" ]; then
        kill $(cat {{default_testdata}}/bitcoind/regtest/bitcoind.pid)
        echo "Regtest bitcoind process stopped."
    else
        echo "Regtest bitcoind.pid file does not exist"
    fi

# delete regtest bitcoind data
[group('regtest')]
clean-regtest:
    rm -rf {{default_testdata}}/bitcoind

# create a regtest wallet
[group('regtest')]
create wallet=default_wallet:
    bitcoin-cli -datadir={{default_testdata}}/bitcoind -regtest createwallet {{wallet}}

# list regtest wallets
[group('regtest')]
list wallet=default_wallet:
    bitcoin-cli -datadir={{default_testdata}}/bitcoind -regtest listwallets

# load regtest wallet
[group('regtest')]
load wallet=default_wallet:
    bitcoin-cli -datadir={{default_testdata}}/bitcoind -regtest loadwallet {{wallet}}

# unload regtest wallet
[group('regtest')]
unload wallet=default_wallet:
    bitcoin-cli -datadir={{default_testdata}}/bitcoind -regtest unloadwallet {{wallet}}

# view debug log for regtest wallet address
[group('regtest')]
debug:
    less +G {{default_testdata}}/bitcoind/regtest/debug.log

# get regtest wallet address
[group('regtest')]
address wallet=default_wallet:
    bitcoin-cli -datadir={{default_testdata}}/bitcoind -regtest -rpcwallet={{wallet}} getnewaddress

# generate n new blocks to given address
[group('regtest')]
generate n address:
    bitcoin-cli -datadir={{default_testdata}}/bitcoind -regtest generatetoaddress {{n}} {{address}}

# get regtest wallet balance
[group('regtest')]
balance wallet=default_wallet:
    bitcoin-cli -datadir={{default_testdata}}/bitcoind -regtest -rpcwallet={{wallet}} getbalance

# list wallet descriptors info, private = (true | false)
[group('regtest')]
descriptors private wallet=default_wallet:
    bitcoin-cli -datadir={{default_testdata}}/bitcoind -regtest -rpcwallet={{wallet}} listdescriptors {{private}} | jq '[.descriptors[].desc]' | grep \"wpkh

# send n btc to address from wallet
[group('regtest')]
send n address wallet=default_wallet:
    bitcoin-cli -named -datadir={{default_testdata}}/bitcoind -regtest -rpcwallet={{wallet}} sendtoaddress address={{address}} amount={{n}}

# manually created bitcoin-cli RPC command, see just rpc help
[group('regtest')]
rpc command wallet=default_wallet:
    bitcoin-cli -named -datadir={{default_testdata}}/bitcoind -regtest -rpcwallet={{wallet}} {{command}}

[group('regtest')]
sign psbt wallet=default_wallet:
    bitcoin-cli -named -datadir={{default_testdata}}/bitcoind -regtest -rpcwallet={{wallet}} walletprocesspsbt psbt={{psbt}}

[group('regtest')]
finalize psbt wallet=default_wallet:
    bitcoin-cli -named -datadir={{default_testdata}}/bitcoind -regtest -rpcwallet={{wallet}} finalizepsbt psbt={{psbt}} extract=true

[group('regtest')]
broadcast tx wallet=default_wallet:
    bitcoin-cli -named -datadir={{default_testdata}}/bitcoind -regtest -rpcwallet={{wallet}} sendrawtransaction {{tx}}

# start nostr in default test data directory
[group('nostr')]
start-nostr:
    @echo "Nostr relay starting"
    nostr-rs-relay -c {{default_testdata}}/nostr/nostr-config.toml & echo $! > {{default_testdata}}/nostr/nostr.pid
    @echo "Nostr process started with PID: $(cat {{default_testdata}}/nostr/nostr.pid)"

# stop nostr
[group('nostr')]
stop-nostr:
    #!/bin/bash
    if [ -f "{{default_testdata}}/nostr/nostr.pid" ]; then
        kill $(cat {{default_testdata}}/nostr/nostr.pid)
        rm -f {{default_testdata}}/nostr/nostr.pid
        echo "Nostr process stopped."
    else
        echo "Nostr nostr.pid file does not exist"
    fi

# delete nostr data
[group('nostr')]
clean-nostr:
    rm -f {{default_testdata}}/nostr/nostr.db*

# remove app sqlite and redb data files
[group('app')]
clean-app:
    rm -f test_data/*/*.redb

# run app with test data
[group('app')]
run *args:
    RUSTFLAGS="-A dead_code" cargo run -p btcsync -- -c ./test_data/app1/btcsync.toml -d ./test_data/app1 {{args}}

# run with test data
[group('app')]
run2 *args:
    RUSTFLAGS="-A dead_code" cargo run -p btcsync -- -c ./test_data/app2/btcsync.toml -d ./test_data/app2 {{args}}

