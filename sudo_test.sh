#!/bin/bash
cd /home/josalba/github/Arka-git
echo "Testing sudo..."
echo "Running sudo apt-get update..."
sudo apt-get update -qq 2>&1 | head -5