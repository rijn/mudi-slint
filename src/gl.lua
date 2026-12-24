-- Adapted from gl-e5800-dashboard (MIT, see docs/dashboard-LICENSE).
local cjson = require "cjson"
local ubus = require "ubus"
local noop = function() end
ngx = setmetatable({
    log = noop, ERR = 1, WARN = 2, NOTICE = 3, INFO = 4, DEBUG = 5,
    timer = { at = function(_, fn, ...) fn(false, ...) return true end },
    sleep = function(s) os.execute("sleep " .. tonumber(s)) end,
    pipe = { spawn = function(cmd)
        if type(cmd) == "table" then
            local q = {}
            for _, a in ipairs(cmd) do q[#q + 1] = "'" .. tostring(a):gsub("'", "'\\''") .. "'" end
            cmd = table.concat(q, " ")
        end
        local h = io.popen(cmd .. " 2>&1")
        local out = h:read("*a") or ""
        h:close()
        local done = false
        local proc = {
            set_timeouts = noop, shutdown = noop,
            wait = function() return true, "exit", 0 end,
            stdout_read_all = function() if done then return "" end done = true return out end,
            stdout_read_line = function() return nil, "closed" end,
            stderr_read_all = function() return "" end,
            write = function() return 0 end,
            kill = function() return true end,
            pid = function() return 0 end,
        }
        return setmetatable(proc, { __index = function() return noop end })
    end },
}, { __index = function() return noop end })
package.loaded["oui.ubus"] = {
    call = function(object, method, params)
        local conn = ubus.connect()
        local res, err = conn:call(object, method, params or {})
        conn:close()
        return res, err
    end,
    send = function(...) local conn = ubus.connect() conn:send(...) conn:close() end,
    objects = function() local conn = ubus.connect() local o = conn:objects() conn:close() return o end,
}
local m = dofile(arg[1])
local ok, res = pcall(m[arg[2]], cjson.decode(arg[3]))
if not ok then io.stderr:write(tostring(res) .. "\n") os.exit(1) end
io.write("\n", cjson.encode(res or {}), "\n")
