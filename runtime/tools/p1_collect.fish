#!/usr/bin/env fish
# Read-only diagnostic wrapper; no settings changes or package installs.
python3 (dirname (status filename))/p1_collect.py $argv
