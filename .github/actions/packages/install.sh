#!/usr/bin/env bash
# Installs $packages from ~/packages. Downloads what is missing there, unless
# $complete says that nothing is.
set -euo pipefail

folder=$HOME/packages
downloads=(-o "Dir::Cache::Archives=$folder" -o APT::Keep-Downloaded-Packages=true)
options=(-y --no-install-recommends "${downloads[@]}")
mkdir -p "$folder/partial"

if [[ ${complete:-} == true ]] && sudo apt-get install "${options[@]}" "$folder"/*.deb; then
	exit
fi

sudo apt-get update
read -ra names <<< "$packages"
sudo apt-get install "${options[@]}" "${names[@]}"
# Leaves out old versions, and what can't be read when saving.
sudo apt-get autoclean "${downloads[@]}"
sudo rm -rf "$folder/partial" "$folder/lock"
sudo chown -R "$(id -u):$(id -g)" "$folder"
