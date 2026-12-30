--!strict
-- night light: warmer colours in the evening.
-- `memphis` only has what plugin.kdl asked for and you said yes to.

local config = memphis.config
local screen = memphis.screen
local DAY = 6500

local shown = DAY
local was_night: boolean? = nil
local forced: boolean? = nil -- set by the tile, until the next evening or morning

-- both in minutes since midnight
local function hours(): (number, number)
	if config.sun and memphis.sun then
		local today = memphis.sun.today() -- nil where the sun doesn't set
		if today then
			return today.set, today.rise
		end
	end
	return config.starts, config.ends
end

local function is_night(): boolean
	local now = memphis.clock.minutes()
	local from, to = hours()
	if from < to then
		return now >= from and now < to
	end
	return now >= from or now < to
end

local tile = memphis.quick.tile({ icon = "night-light.svg", title = "Night light" })

local function update(fade: number)
	local night = is_night()
	if night ~= was_night then
		was_night, forced = night, nil
	end

	local on = night
	if forced ~= nil then
		on = forced
	end

	local want = if on then config.warmth else DAY
	if want ~= shown then
		screen.set_warmth(want, { fade = fade })
		shown = want
	end

	local from, to = hours()
	local time = memphis.clock.format
	tile.set({ on = on, detail = if on then `Until {time(to)}` else `From {time(from)}` })
end

local function toggle()
	forced = shown == DAY
	update(1)
end

tile.on_click(toggle)
memphis.shortcut.on("toggle", toggle)
memphis.on("config", function() update(1) end)
memphis.on("wake", function() update(1) end)
memphis.every(60, function() update(config.fade * 60) end)
update(1)
