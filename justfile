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

# build the project
[group('dev')]
build: fmt
    cargo build


# test the project
[group('dev')]
test:
    cargo test

# start regtest bitcoind in /tmp/bitcoind directory
[group('regtest')]
start-bitcoind:
    mkdir -p {{default_testdata}}/bitcoind; bitcoind -datadir={{default_testdata}}/bitcoind -regtest -server -fallbackfee=0.0002 -rpcallowip=0.0.0.0/0 -rpcbind=0.0.0.0 -blockfilterindex=1 -peerblockfilters=1 -daemon

# stop regtest bitcoind
[group('regtest')]
stop-bitcoind:
    pkill bitcoind

# stop and delete regtest bitcoind data
[group('regtest')]
clean-regtest: stop-bitcoind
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

# remove test sqlite and redb data files
[group('test')]
clean-test:
    rm test_data*/*.sqlite test_data*/*.redb

# run with test data
[group('test')]
run *args:
    cargo run -- -c ./test_data/btcsync.toml -d ./test_data {{args}}

# run with test data
[group('test')]
run2 *args:
    cargo run -- -c ./test_data2/btcsync.toml -d ./test_data2 {{args}}

