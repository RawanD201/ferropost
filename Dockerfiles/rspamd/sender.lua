-- Mail that shows a sender it does not come from.
--
-- Postfix lets a signed-in user send only with an envelope address of their
-- own, but people read the From line: it must name the same address. Mail
-- from outside that shows an address of a domain hosted here, or of a domain
-- whose DMARC policy asks for it, goes to Junk unless SPF or DKIM proves it.

local N = 'ferropost_sender'

-- "Ann+tag@Shop.test" and "ann@shop.test" are one address.
local function plain(addr)
  local user, domain = (addr or ''):lower():match('^(.+)@([^@]+)$')
  if not user then
    return nil
  end
  return (user:gsub('(.)%+.*$', '%1')) .. '@' .. domain
end

-- Why a signed-in user's From line is refused, or nil.
local function forged(task, user)
  local headers = task:get_header_full('From')
  if not headers or #headers == 0 then
    return nil
  end
  if #headers > 1 then
    return 'more than one From line'
  end
  local own = { [plain(user) or ''] = true }
  for _, from in ipairs(task:get_from('smtp') or {}) do
    own[plain(from.addr) or ''] = true
  end
  own[''] = nil
  local shown = task:get_from('mime')
  if not shown or #shown == 0 then
    return 'the From line has no address'
  end
  for _, from in ipairs(shown) do
    if not own[plain(from.addr) or ''] then
      return 'you may not send as ' .. (from.addr or '')
    end
  end
  return nil
end

rspamd_config:register_symbol({
  name = 'FERROPOST_FORGED_LOGIN',
  type = 'prefilter',
  priority = 10,
  score = 0.0,
  group = N,
  callback = function(task)
    local user = task:get_user()
    if not user or user == '' then
      return
    end
    local why = forged(task, user)
    if why then
      task:insert_result('FERROPOST_FORGED_LOGIN', 1.0, why)
      task:set_pre_result('reject', 'Sender address rejected: ' .. why, N)
    end
  end,
})

-- The domains hosted here, from the file the core keeps. Those rspamd signs
-- for are hosted too; domains sent through a relay are only in the file.
local hosted = {}
local list = io.open('/var/lib/rspamd/ferropost_domains', 'r')
if list then
  for line in list:lines() do
    local domain = line:match('^%s*(%S+)')
    if domain then
      hosted[domain:lower()] = true
    end
  end
  list:close()
end
local signing = rspamd_config:get_all_opt('dkim_signing')
if signing and type(signing.domain) == 'table' then
  for domain in pairs(signing.domain) do
    hosted[domain:lower()] = true
  end
end

local PROVEN = { 'DMARC_POLICY_ALLOW', 'DMARC_POLICY_ALLOW_WITH_FAILURES' }
local ASKED = { 'DMARC_POLICY_QUARANTINE', 'DMARC_POLICY_REJECT' }
-- An answer DNS did not give proves nothing either way.
local UNKNOWN = { 'DMARC_DNSFAIL', 'R_SPF_DNSFAIL', 'R_DKIM_TEMPFAIL' }

local function any(task, symbols)
  for _, name in ipairs(symbols) do
    if task:has_symbol(name) then
      return true
    end
  end
  return false
end

-- Whether SPF or DKIM passed for the shown domain itself, for one without DMARC.
local function aligned(task, domain)
  local envelope = task:get_from('smtp')
  if task:has_symbol('R_SPF_ALLOW') and envelope and envelope[1]
      and (envelope[1].domain or ''):lower() == domain then
    return true
  end
  local dkim = task:get_symbol('R_DKIM_ALLOW')
  for _, option in ipairs(dkim and dkim[1].options or {}) do
    if option:lower():match('^([^:]+)') == domain then
      return true
    end
  end
  return false
end

rspamd_config:register_symbol({
  name = 'FERROPOST_UNPROVEN_SENDER',
  type = 'postfilter',
  score = 0.0,
  group = N,
  callback = function(task)
    local user, ip = task:get_user(), task:get_ip()
    if (user and user ~= '') or not ip or not ip:is_valid()
        or ip:to_string():match('^127%.') or ip:to_string() == '::1' then
      return
    end
    if any(task, PROVEN) then
      return
    end
    local why
    -- SPF is not looked up for a private address (a Docker gateway that
    -- hides the client), so a policy that fails there may be an SPF pass.
    if not ip:is_local() and any(task, ASKED) then
      why = 'the DMARC policy of the domain'
    elseif not any(task, UNKNOWN) then
      for _, from in ipairs(task:get_from('mime') or {}) do
        local domain = (from.domain or ''):lower()
        if hosted[domain] and not aligned(task, domain) then
          why = domain .. ' is hosted here'
        end
      end
    end
    if why then
      task:insert_result('FERROPOST_UNPROVEN_SENDER', 1.0, why)
      -- "least": a message that is refused anyway stays refused.
      task:set_pre_result('add header', 'Unproven sender: ' .. why, N, nil, nil, 'least')
    end
  end,
})
