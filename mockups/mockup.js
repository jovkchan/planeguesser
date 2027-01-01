(function(){
  'use strict';

  /* ============================================================
     Pixel sprites
     ============================================================ */
  var AVS = {
    mug: {
      bg:'#9fd3e6',
      p:{k:'#1a2430', b:'#fbf1da', l:'#8b5a36', w:'#ffffff'},
      rows:[
        '...w..w...',
        '....w..w..',
        '.kkkkkkkk.',
        '.kbbbbbbk.',
        '.kbllllbk.',
        '.kbllllbkk',
        '.kbllllbkk',
        '.kbbbbbbkk',
        '..kkkkkk..',
        '..........'
      ]
    },
    cat: {
      bg:'#ffe6a8',
      p:{k:'#1a2430', g:'#e9a052', w:'#fff6df'},
      rows:[
        'k........k',
        'kk......kk',
        'kkkkkkkkkk',
        'kggggggggk',
        'kgwkggkwgk',
        'kggggggggk',
        'kgggkkgggk',
        'kggggggggk',
        '.kkkkkkkk.',
        '..........'
      ]
    },
    calc: {
      bg:'#f7d98b',
      p:{k:'#1a2430', g:'#8fd0a8', G:'#d7f5c8', l:'#f4e8cd'},
      rows:[
        '.kkkkkkkk.',
        '.kggggggk.',
        '.kGggggGk.',
        '.kggggggk.',
        '.kkkkkkkk.',
        '.klklklkk.',
        '.klklklkk.',
        '.klklklkk.',
        '.kkkkkkkk.',
        '..........'
      ]
    },
    plant: {
      bg:'#d5e9f0',
      p:{k:'#1a2430', g:'#6fbf8b', G:'#a9e3ad', p:'#cf7d55'},
      rows:[
        '....GG....',
        '...GggG...',
        '..GggggG..',
        '.GggggggG.',
        '..gggggg..',
        '...gggg...',
        '...kkkk...',
        '...kpppk..',
        '...kpppk..',
        '...kkkk...'
      ]
    },
    stapler: {
      bg:'#f5dfb3',
      p:{k:'#1a2430', r:'#d9534f', m:'#c9c2b2'},
      rows:[
        '..........',
        '...kkkkkk.',
        '..krrrrrrk',
        '.krrrrrrrk',
        '.krrrrrrrk',
        '.kkkkkkkkk',
        '.kmmmmmmmk',
        '.kkkkkkkkk',
        '..........',
        '..........'
      ]
    },
    monitor: {
      bg:'#f2e2bd',
      p:{k:'#1a2430', b:'#d9c8a4', g:'#2f6f6a', G:'#8fe0c0'},
      rows:[
        '.kkkkkkkk.',
        '.kbbbbbbk.',
        '.kbgggggk.',
        '.kbgGGggk.',
        '.kbgggggk.',
        '.kbbbbbbk.',
        '.kkkkkkkk.',
        '....kk....',
        '...kkkk...',
        '..........'
      ]
    }
  };

  var MONO = {
    chat:[
      '.######.',
      '########',
      '########',
      '########',
      '.######.',
      '..##....',
      '..#.....',
      '........'
    ],
    plane:[
      '....##....',
      '....##....',
      '..######..',
      '##########',
      '....##....',
      '....##....',
      '...####...',
      '..##..##..',
      '..........',
      '..........'
    ],
    lock:[
      '..######..',
      '.##....##.',
      '.##....##.',
      '##########',
      '##########',
      '####..####',
      '####..####',
      '##########',
      '##########',
      '..........'
    ]
  };

  var PENCIL = {
    p:{k:'#1a2430', y:'#f2c14e', Y:'#ffe08a'},
    rows:[
      '......kkk',
      '.....kyyk',
      '....kyyyk',
      '...kYyyk.',
      '..kYyyk..',
      '.kYyyk...',
      '.kkkk....',
      '.kk......',
      '.........'
    ]
  };

  /* Ammo sprites (emoji-inspired, 12x12 except pencil) */
  var AMMO = {
    paper: {
      name:'纸团', sub:'默认弹药',
      p:{k:'#1a2430', w:'#fff8e7', g:'#d9cdb3'},
      rows:[
        '............',
        '....kkkk....',
        '...kwwwwk...',
        '..kwwggwwk..',
        '.kwwgwwgwwk.',
        '.kwgwwwwgwk.',
        '.kwwgwwgwwk.',
        '..kwwggwwk..',
        '...kwggwk...',
        '....kkkk....',
        '............',
        '............'
      ]
    },
    pencil: {
      name:'铅笔', sub:'啪地折断',
      p:PENCIL.p, rows:PENCIL.rows
    },
    poop: {
      name:'便便', sub:'棕色摊开',
      p:{k:'#3a2418', b:'#8b5a36', B:'#b07a4e', w:'#ffffff'},
      rows:[
        '............',
        '.....kkk....',
        '....kBBBk...',
        '...kBbbbBk..',
        '..kBbbbbbBk.',
        '.kBbbbbbbbBk',
        '.kbbbbbbbbbk',
        '.kbwkbbkwbk.',
        '.kbbbbbbbbbk',
        '..kbbbbbbk..',
        '...kkkkkk...',
        '............'
      ]
    },
    coffee: {
      name:'咖啡', sub:'咖啡渍四溅',
      p:{k:'#1a2430', w:'#fbf1da', b:'#8b5a36', s:'#c9c2b2'},
      rows:[
        '............',
        '....s..s....',
        '...s..s.....',
        '.kkkkkkkkkk.',
        '.kwwwwwwwwk.',
        '.kwbbbbbbwk.',
        '..kwbbbbwk..',
        '...kwwwwk...',
        '....kkkk....',
        '............',
        '............',
        '............'
      ]
    },
    slipper: {
      name:'拖鞋', sub:'拍脸翻转',
      p:{k:'#1a2430', r:'#d9534f', R:'#f08a84', y:'#f2c14e', Y:'#ffe08a'},
      rows:[
        '............',
        '...kkkkkk...',
        '..kRRRRRRk..',
        '.krrrrrrrrk.',
        '.krrrrrrrrk.',
        '.krrrkkrrrk.',
        '.krrrrrrrrk.',
        '.kYYYYYYYYk.',
        '..kYYYYYYk..',
        '...kkkkkk...',
        '............',
        '............'
      ]
    },
    fish: {
      name:'咸鱼', sub:'拍击冒“咸”',
      p:{k:'#1a2430', g:'#9bb6aa', w:'#eef5ef', d:'#4e7188'},
      rows:[
        '............',
        '....kkkkk...',
        '..kkgggggkk.',
        '.kwkkggggggk',
        '.kwwgggggggk',
        '..kkgggggkk.',
        '....kkkkkk..',
        '.....kgwgk..',
        '......kkk...',
        '............',
        '............',
        '............'
      ]
    },
    cannon: {
      name:'人间大炮', sub:'满 90 分可用 · 太空人旋转',
      p:{k:'#1a2430', w:'#f4e8cd', W:'#fff8e6', v:'#4e7188', V:'#8fb4c9', r:'#cf3d4a', g:'#f2c14e'},
      rows:[
        '....kkkk....',
        '...kwwwwk...',
        '..kwWwwwwk..',
        '..kwvvvvvk..',
        '..kwvVVvvk..',
        '..kwwwwwwk..',
        '.kkwrrrrwkk.',
        '.kwkwwwwkwk.',
        '..kwwwwwwk..',
        '..kwk..kwk..',
        '..kgk..kgk..',
        '...kk..kk...'
      ]
    }
  };

  function pixAmmo(name, scale){
    var sp = AMMO[name]; if(!sp) return '';
    return pixColorSprite(sp, scale);
  }

  function esc(s){
    return String(s).replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;');
  }

  function pixAvatar(name, scale){
    var sp = AVS[name]; if(!sp) return '';
    var rows = sp.rows, h = rows.length, w = rows[0].length;
    var out = '<svg xmlns="http://www.w3.org/2000/svg" width="'+(w*scale)+'" height="'+(h*scale)+'" viewBox="0 0 '+w+' '+h+'" shape-rendering="crispEdges">';
    var bg = sp.bg || '#fff3d6';
    out += '<rect width="'+w+'" height="'+h+'" fill="'+bg+'"/>';
    for(var y=0;y<h;y++){
      var row = rows[y];
      if(!row) continue;
      for(var x=0;x<row.length;x++){
        var ch = row[x]; if(ch === '.' || ch === ' ') continue;
        var col = sp.p[ch]; if(!col) continue;
        out += '<rect x="'+x+'" y="'+y+'" width="1" height="1" fill="'+col+'"/>';
      }
    }
    out += '</svg>';
    return out;
  }

  function pixMono(name, scale, color){
    var rows = MONO[name]; if(!rows) return '';
    var h = rows.length, w = rows[0].length;
    var out = '<svg xmlns="http://www.w3.org/2000/svg" width="'+(w*scale)+'" height="'+(h*scale)+'" viewBox="0 0 '+w+' '+h+'" shape-rendering="crispEdges">';
    for(var y=0;y<h;y++){
      var row = rows[y];
      for(var x=0;x<row.length;x++){
        if(row[x] !== '#') continue;
        out += '<rect x="'+x+'" y="'+y+'" width="1" height="1" fill="'+color+'"/>';
      }
    }
    out += '</svg>';
    return out;
  }

  function pixColorSprite(sp, scale){
    var rows = sp.rows, h = rows.length, w = rows[0].length;
    var out = '<svg xmlns="http://www.w3.org/2000/svg" width="'+(w*scale)+'" height="'+(h*scale)+'" viewBox="0 0 '+w+' '+h+'" shape-rendering="crispEdges">';
    for(var y=0;y<h;y++){
      var row = rows[y];
      for(var x=0;x<row.length;x++){
        var ch = row[x]; var col = sp.p[ch]; if(!col) continue;
        out += '<rect x="'+x+'" y="'+y+'" width="1" height="1" fill="'+col+'"/>';
      }
    }
    return out + '</svg>';
  }

  function hydrateAvatarsAndIcons(root){
    root.querySelectorAll('[data-avatar]').forEach(function(el){
      var name = el.getAttribute('data-avatar');
      var scale = parseInt(el.getAttribute('data-scale') || '4', 10);
      el.innerHTML = pixAvatar(name, scale);
    });
    root.querySelectorAll('[data-icon]').forEach(function(el){
      var name = el.getAttribute('data-icon');
      var scale = parseInt(el.getAttribute('data-scale') || '2', 10);
      var color = '#1a2430';
      if(el.closest('.lb-brand')) color = '#f2c14e';
      else if(el.closest('.lock-avatar')) color = '#7b9a8d';
      else if(el.closest('.hud-chat') || el.closest('.m-chat')) color = '#1a2430';
      else if(el.closest('.chat-dock')) color = '#f2c14e';
      else if(el.closest('.rc-ico')) color = '#1a2430';
      else if(el.closest('.fire-btn') || el.closest('.m-fire-btn')) color = '#1a2430';
      el.innerHTML = pixMono(name, scale, color);
    });
    root.querySelectorAll('[data-ammo]').forEach(function(el){
      var name = el.getAttribute('data-ammo');
      var scale = parseInt(el.getAttribute('data-scale') || '2', 10);
      el.innerHTML = pixAmmo(name, scale);
    });
  }

  /* ============================================================
     Board geometry
     ============================================================ */
  var COLS = 'ABCDEFGHIJ';
  var DIRS = {
    up:    [[0,0],[1,-2],[1,-1],[1,0],[1,1],[1,2],[2,0],[3,-1],[3,0],[3,1]],
    right: [[0,0],[-2,-1],[-1,-1],[0,-1],[1,-1],[2,-1],[0,-2],[-1,-3],[0,-3],[1,-3]],
    down:  [[0,0],[-1,2],[-1,1],[-1,0],[-1,-1],[-1,-2],[-2,0],[-3,1],[-3,0],[-3,-1]],
    left:  [[0,0],[2,1],[1,1],[0,1],[-1,1],[-2,1],[0,2],[1,3],[0,3],[-1,3]]
  };
  var PARTS = ['nose','wing','wing','fuselage','wing','wing','fuselage','tail','fuselage','tail'];

  function planeCells(dir, nose){
    return DIRS[dir].map(function(o, i){
      return {r:nose[0]+o[0], c:nose[1]+o[1], part:PARTS[i]};
    });
  }

  function renderBoard(mount, cfg){
    var b = document.createElement('div');
    b.className = 'board';
    if(cfg.cell) b.style.setProperty('--cell', cfg.cell + 'px');

    var map = {};
    (cfg.planes || []).forEach(function(pl){
      planeCells(pl.dir, pl.nose).forEach(function(pc){
        if(pc.r < 0 || pc.r > 9 || pc.c < 0 || pc.c > 9){
          console.warn('plane out of bounds', pl, pc); return;
        }
        var key = pc.r + ',' + pc.c;
        var inked = pl.ink ? (typeof pl.ink.has === 'function' ? pl.ink.has(key) : !!pl.ink[key]) : true;
        map[key] = {
          n: pl.n, part: pc.part,
          ghost: pl.ink ? !inked : false,
          badge: !!pl.badges && pc.part === 'nose' && inked
        };
      });
    });
    (cfg.revealedPlanes || []).forEach(function(pl){
      planeCells(pl.dir, pl.nose).forEach(function(pc){
        if(pc.r < 0 || pc.r > 9 || pc.c < 0 || pc.c > 9) return;
        var key = pc.r + ',' + pc.c;
        if(!map[key]) map[key] = {revealed:true};
      });
    });

    var html = '<div class="corner"></div>';
    for(var c=0;c<10;c++) html += '<div class="col-lab">' + COLS[c] + '</div>';

    for(var r=0;r<10;r++){
      html += '<div class="row-lab">' + (r+1) + '</div>';
      for(var col=0;col<10;col++){
        var key = r + ',' + col;
        var cc = map[key];
        var mk = (cfg.marks || {})[key];
        var cls = 'cell';
        if((r + col) % 2 === 1) cls += ' alt';
        if(cc){
          if(cc.ghost) cls += ' ghost';
          else if(cc.revealed) cls += ' revealed';
          else cls += ' plane p' + cc.n + ' ' + cc.part;
        }
        if(cfg.selected && cfg.selected[0] === r && cfg.selected[1] === col) cls += ' selected';
        var inner = '';
        if(cc && cc.badge) inner += '<span class="pbadge">' + cc.n + '</span>';
        if(mk){
          if(mk.kind === '?') inner += '<span class="mark m-q">?</span>';
          else {
            var mcls = mk.kind === '!' ? 'ex' : mk.kind;
            inner += '<span class="mark m-' + mcls + '"><span class="mb">' + mk.kind + '</span></span>';
          }
        }
        html += '<div class="' + cls + '" data-r="' + r + '" data-c="' + col + '" data-coord="' + COLS[col] + (r+1) + '">' + inner + '</div>';
      }
    }
    b.innerHTML = html;
    mount.appendChild(b);
    return b;
  }

  /* ============================================================
     Shared wall strip + icons
     ============================================================ */
  function windowSVG(){
    var s = '<svg xmlns="http://www.w3.org/2000/svg" width="224" height="50" viewBox="0 0 224 50" shape-rendering="crispEdges">';
    s += '<rect width="224" height="50" fill="#0a1a27"/>';
    s += '<rect x="0" y="0" width="224" height="14" fill="#0e2333"/>';
    s += '<rect x="170" y="7" width="12" height="12" fill="#f2e2a4"/><rect x="173" y="6" width="6" height="14" fill="#f2e2a4"/><rect x="176" y="4" width="2" height="2" fill="#c9b06f"/>';
    s += '<rect x="28" y="9" width="2" height="2" fill="#9fd3e6"/><rect x="66" y="5" width="2" height="2" fill="#9fd3e6"/><rect x="112" y="11" width="2" height="2" fill="#e9d9a0"/><rect x="148" y="4" width="2" height="2" fill="#9fd3e6"/><rect x="204" y="16" width="2" height="2" fill="#e9d9a0"/>';
    var blds = [
      [4,22,26,28,'#122c3d'], [32,30,18,20,'#18394d'], [52,18,24,32,'#0f2838'],
      [78,26,16,24,'#1a3d50'], [96,12,26,38,'#122f42'], [124,24,20,26,'#173a4d'],
      [146,32,16,18,'#112b3c'], [164,22,22,28,'#1b3f52'], [188,28,26,22,'#132d3f']
    ];
    blds.forEach(function(b, bi){
      s += '<rect x="'+b[0]+'" y="'+b[1]+'" width="'+b[2]+'" height="'+b[3]+'" fill="'+b[4]+'"/>';
      for(var wy=b[1]+4; wy<b[1]+b[3]-3; wy+=7){
        for(var wx=b[0]+4; wx<b[0]+b[2]-3; wx+=7){
          var lit = ((wx + wy + bi*5) % 4 === 0);
          s += '<rect x="'+wx+'" y="'+wy+'" width="3" height="3" fill="'+(lit ? '#f2c14e' : '#234a5c')+'"/>';
        }
      }
    });
    s += '<rect x="0" y="46" width="224" height="4" fill="#06100d"/>';
    s += '<rect x="72" y="0" width="4" height="50" fill="#06100d"/><rect x="148" y="0" width="4" height="50" fill="#06100d"/><rect x="0" y="22" width="224" height="3" fill="#06100d"/>';
    return s + '</svg>';
  }

  function clockSVG(){
    return '<svg xmlns="http://www.w3.org/2000/svg" width="50" height="50" viewBox="0 0 25 25" shape-rendering="crispEdges">' +
      '<rect x="2" y="1" width="21" height="23" fill="#07110f"/><rect x="1" y="3" width="23" height="19" fill="#07110f"/>' +
      '<rect x="3" y="2" width="19" height="21" fill="#c8b792"/><rect x="4" y="3" width="17" height="19" fill="#fbf3e0"/>' +
      '<rect x="5" y="4" width="2" height="2" fill="#1a2430"/><rect x="18" y="4" width="2" height="2" fill="#1a2430"/><rect x="5" y="18" width="2" height="2" fill="#1a2430"/><rect x="18" y="18" width="2" height="2" fill="#1a2430"/>' +
      '<rect x="12" y="6" width="2" height="8" fill="#1a2430"/><rect x="12" y="12" width="7" height="2" fill="#1a2430"/><rect x="11" y="11" width="4" height="4" fill="#cf3d4a"/>' +
      '</svg>';
  }

  function buildWalls(){
    document.querySelectorAll('.wall-strip').forEach(function(w){
      w.innerHTML =
        '<div class="ws-window">' + windowSVG() + '</div>' +
        '<div class="sticky s1">周报</div><div class="sticky s2">KPI?</div><div class="sticky s3">摸鱼</div>' +
        '<div class="ws-clock">' + clockSVG() + '</div>' +
        '<div class="ws-plaque"><b>周五 16:48</b> · 空调 26°C · 打印机又卡纸了</div>';
    });
  }

  /* ============================================================
     Battle screen data
     ============================================================ */
  var BATTLE_OWN = {
    cell: 38,
    planes: [
      {n:1, dir:'up',    nose:[0,2], badges:true},
      {n:2, dir:'right', nose:[3,8], badges:true},
      {n:3, dir:'down',  nose:[9,6], badges:true}
    ],
    marks: {
      '1,3':{kind:'!'},
      '3,6':{kind:'O'},
      '8,5':{kind:'!'},
      '4,4':{kind:'?'}, '6,1':{kind:'?'}, '8,1':{kind:'?'}, '9,3':{kind:'?'}, '0,8':{kind:'?'}, '7,0':{kind:'?'}
    }
  };

  var E1 = {n:1, dir:'up', nose:[0,7]};
  var BATTLE_ENEMY = {
    cell: 38,
    revealedPlanes: [E1],
    marks: {
      '0,7':{kind:'X'},
      '5,2':{kind:'O'},
      '7,5':{kind:'!'}, '7,6':{kind:'!'},
      '0,2':{kind:'?'}, '0,4':{kind:'?'}, '1,2':{kind:'?'}, '2,3':{kind:'?'}, '4,0':{kind:'?'}
    },
    selected: [6,5] // F7
  };

  function renderPips(container, statuses, noteText){
    var colors = {full:'#7fd1ae', light:'#f2c14e', heavy:'#e9723a', down:'#6b4a47'};
    var html = '';
    statuses.forEach(function(st){
      html += '<span class="pip' + (st === 'down' ? ' down' : '') + '" title="'+st+'">' + pixMono('plane', 2, colors[st] || colors.full) + '</span>';
    });
    if(noteText) html += '<span class="pip-note">' + noteText + '</span>';
    container.innerHTML = html;
  }

  /* ============================================================
     Deploy screen data
     ============================================================ */
  var DEPLOY_P3_INK = (function(){
    var s = {};
    ['6,2','7,0','7,1','7,2','7,3','7,4','8,2'].forEach(function(k){ s[k] = true; });
    return s;
  })();

  var DEPLOY_BOARD = {
    cell: 40,
    planes: [
      {n:1, dir:'up',   nose:[0,2], badges:true},
      {n:2, dir:'left', nose:[5,6], badges:true},
      {n:3, dir:'up',   nose:[6,2], badges:false, ink:DEPLOY_P3_INK}
    ]
  };

  function buildAnatomy(el){
    // 5 cols x 4 rows
    var cells = [
      ['empty','empty',{c:'nose',t:'机头'},'empty','empty'],
      [{c:'wing',t:'机翼'},{c:'wing',t:''},{c:'fuselage',t:'机身'},{c:'wing',t:''},{c:'wing',t:'机翼'}],
      ['empty','empty',{c:'fuselage',t:'机身'},'empty','empty'],
      ['empty',{c:'tail',t:'尾翼'},{c:'fuselage',t:'机身'},{c:'tail',t:'尾翼'},'empty']
    ];
    var html = '';
    cells.forEach(function(row){
      row.forEach(function(cell){
        if(cell === 'empty') html += '<div class="ra-cell empty"></div>';
        else html += '<div class="ra-cell ' + cell.c + '">' + cell.t + '</div>';
      });
    });
    el.innerHTML = html;
  }

  function buildAnaGrid(el){
    var cells = [
      'empty','empty',['nose','机头'],'empty','empty',
      ['wing','机翼'],['wing','翼'],['fuselage','机身'],['wing','翼'],['wing','机翼'],
      'empty','empty',['fuselage','机身'],'empty','empty',
      'empty',['tail','尾翼'],['fuselage','机身'],['tail','尾翼'],'empty'
    ];
    var html = '';
    cells.forEach(function(c){
      if(c === 'empty') html += '<div class="ana-cell empty"></div>';
      else html += '<div class="ana-cell ' + c[0] + '">' + c[1] + '</div>';
    });
    el.innerHTML = html;
  }

  /* ============================================================
     Lobby data
     ============================================================ */
  var LOBBY_MSGS = [
    {type:'sys', text:'欢迎来到茶水间 · 端到端加密 · 消息不落盘 · 阅后即焚：看到后 5 秒变乱码'},
    {type:'msg', av:'cat', name:'表格侠·老王', time:'14:02', text:'下午三点，谁还没交周报？', burn:true, burnt:true, garble:'锟斤拷烫烫烫屯屯屯▒░▓█'},
    {type:'msg', av:'mug', name:'摸鱼专员·阿工', role:'你', time:'14:02', text:'先别催，等我炸完这一局。', self:true},
    {type:'msg', av:'calc', name:'咖啡机守护者', time:'14:03', text:'咖啡机又报 E04 了，谁去踹一脚？', burn:true, burning:true, burnLeft:3, burnPct:60},
    {type:'room', host:'表格侠·老王', code:'482 917', seats:'1 / 2', sub:'工位空袭 · 等待 1 位同事'},
    {type:'msg', av:'plant', name:'实习生·小周', time:'14:04', text:'我进来了，怎么画飞机？在线等，挺急的'},
    {type:'msg', av:'stapler', name:'前台·小美', time:'14:04', text:'下一局带我一个，我先观战。', emotes:['mug','mug']}
  ];

  var LOBBY_PEERS = [
    {av:'mug', name:'摸鱼专员·阿工', status:'空闲 · 正在茶水间', flag:'你', fcls:'me'},
    {av:'cat', name:'表格侠·老王', status:'房间 482 917 · 可加入', flag:'房主', fcls:'room'},
    {av:'calc', name:'咖啡机守护者', status:'空闲'},
    {av:'plant', name:'实习生·小周', status:'空闲 · 刚加入'},
    {av:'stapler', name:'前台·小美', status:'空闲'}
  ];

  function renderLobby(){
    var box = document.getElementById('lb-msgs');
    if(!box) return;
    var html = '';
    LOBBY_MSGS.forEach(function(m){
      if(m.type === 'sys'){
        html += '<div class="sys-msg">' + esc(m.text) + '</div>';
        return;
      }
      if(m.type === 'room'){
        html += '<div class="room-card">' +
          '<span class="rc-ico" data-icon="plane"></span>' +
          '<div class="rc-info"><b>' + esc(m.host) + ' 的房间</b><small>' + esc(m.sub) + ' · ' + esc(m.seats) + '</small></div>' +
          '<span class="rc-code">' + esc(m.code) + '</span>' +
          '<button class="rc-join" type="button">加入房间</button>' +
          '</div>';
        return;
      }
      var bubble;
      if(m.burnt){
        bubble = '<span class="garble" title="原文已销毁，只剩乱码">' + esc(m.garble) + '</span>';
      }else{
        bubble = esc(m.text);
      }
      if(m.emotes){
        m.emotes.forEach(function(em){
          bubble += '<span class="emote-inline">' + pixAvatar(em, 2) + '</span>';
        });
      }
      if(m.burning){
        bubble += '<span class="burn-strip">' +
          '<span class="burn-flame">🔥</span>' +
          '<span class="burn-left">看到后 <b>' + m.burnLeft + '</b> 秒变乱码</span>' +
          '<i class="burn-track"><em style="width:' + m.burnPct + '%"></em></i>' +
          '</span>';
      }
      var tag = '';
      if(m.burnt) tag = '<span class="burn-tag dead">🔥 已焚毁</span>';
      else if(m.burn) tag = '<span class="burn-tag">🔥 阅后即焚</span>';
      var bcls = 'msg-bubble' + (m.burn ? ' burn' : '') + (m.burnt ? ' burnt' : '') + (m.burning ? ' burning' : '');
      html += '<div class="msg-row' + (m.self ? ' self' : '') + '">' +
        '<span class="msg-av">' + pixAvatar(m.av, 3) + '</span>' +
        '<div class="msg-body">' +
          '<div class="msg-meta"><b>' + esc(m.name) + '</b>' + (m.role ? '<span class="role">' + esc(m.role) + '</span>' : '') + tag + '<span>' + esc(m.time) + '</span></div>' +
          '<div class="' + bcls + '">' + bubble + '</div>' +
        '</div>' +
        '</div>';
    });
    box.innerHTML = html;

    var peersEl = document.getElementById('lb-peers');
    if(peersEl){
      var ph = '';
      LOBBY_PEERS.forEach(function(p){
        ph += '<div class="peer">' +
          '<span class="msg-av">' + pixAvatar(p.av, 3) + '</span>' +
          '<div class="peer-info"><b>' + esc(p.name) + '</b><small class="' + (p.fcls === 'room' ? 'hot' : '') + '">' + esc(p.status) + '</small></div>' +
          (p.flag ? '<span class="peer-flag ' + (p.fcls || '') + '">' + esc(p.flag) + '</span>' : '') +
          '</div>';
      });
      peersEl.innerHTML = ph;
    }
  }

  /* ============================================================
     Dice + palette
     ============================================================ */
  var PIPS = {
    1:[4], 2:[0,8], 3:[0,4,8], 4:[0,2,6,8], 5:[0,2,4,6,8], 6:[0,2,3,5,6,8]
  };
  function renderDie(el, n){
    if(!el) return;
    var on = PIPS[n] || [];
    var h = '';
    for(var i=0;i<9;i++) h += '<i class="' + (on.indexOf(i) >= 0 ? '' : 'off') + '"></i>';
    el.innerHTML = h;
  }

  function renderPalette(){
    var el = document.getElementById('palette');
    if(!el) return;
    var cols = [
      ['#1a2430','墨蓝 INK','描边 / 正文'],
      ['#f4e8cd','格纸米白 PAPER','棋盘 / 纸张面板'],
      ['#f2c14e','高亮黄 HIGHLIGHT','己方 / 主按钮 / 轻伤'],
      ['#cf3d4a','印章红 STAMP','击毁 / 强调'],
      ['#e9723a','重伤橙 HEAVY','机身重伤 / 警示'],
      ['#1f3d33','深夜绿 DESK','桌面 / 场景底色']
    ];
    el.innerHTML = cols.map(function(c){
      return '<div class="sw"><i style="--c:' + c[0] + '"></i><div><b>' + c[1] + '</b><small>' + c[2] + '</small></div></div>';
    }).join('');
  }

  function renderAmmoShow(){
    var el = document.getElementById('ammo-show');
    if(!el) return;
    var list = [
      ['paper','默认'],['pencil','基础'],['poop','emoji'],['coffee','emoji'],['slipper','emoji'],['fish','不可思议'],['cannon','终极 · 90 分']
    ];
    var h = '';
    list.forEach(function(it){
      var sp = AMMO[it[0]];
      h += '<div class="ashow' + (it[0] === 'cannon' ? ' cannon' : '') + '">' +
        '<span class="ashow-ico">' + pixAmmo(it[0], 3) + '</span>' +
        '<b>' + sp.name + '</b><small>' + sp.sub + '</small><em>' + it[1] + '</em></div>';
    });
    h += '<div class="ashow more"><b>更多（P1 占位）</b><small>橡皮 · 便利贴 · 图钉 · 回形针 · 奶茶 · 番茄 · 鸡蛋 · 香蕉皮 · 卷纸 · 便当 · 马桶搋 · 灭火器 · 飞碟 · 榴莲 · 老板的保温杯 · 键盘 · 泡面</small></div>';
    el.innerHTML = h;
  }

  // 人间大炮：太空人零重力翻滚旋转帧预览（发射时 720°–1080° + 星屑拖尾 + 3×3 连爆）
  function renderAstroShow(){
    var el = document.getElementById('astro-show');
    if(!el) return;
    var frames = [0, 60, 120, 180, 240, 300];
    var html = '<div class="astro-strip">';
    frames.forEach(function(deg, i){
      html += '<div class="astro-frame' + (i === 0 ? ' on' : '') + '"><span style="transform:rotate(' + deg + 'deg)">' + pixAmmo('cannon', 4) + '</span></div>';
    });
    html += '<div class="astro-cap"><b>人间大炮 · 太空人旋转</b><small>零重力翻滚 720°–1080° · 星屑拖尾 · 命中后 3×3 连爆；可开“减少动效”关闭旋转</small></div></div>';
    el.innerHTML = html;
  }

  /* ============================================================
     Hydrate page
     ============================================================ */
  buildWalls();
  hydrateAvatarsAndIcons(document);

  // battle boards
  renderBoard(document.getElementById('own-board'), BATTLE_OWN);
  renderBoard(document.getElementById('enemy-board'), BATTLE_ENEMY);
  renderPips(document.getElementById('pips-left'), ['light','heavy','light'], '3 / 3');
  renderPips(document.getElementById('pips-right'), ['down','full','full'], '2 / 3');
  renderPips(document.getElementById('m-pips'), ['down','full','full'], '');

  // mobile board
  renderBoard(document.getElementById('m-board'), {
    cell: 30,
    revealedPlanes: BATTLE_ENEMY.revealedPlanes,
    marks: BATTLE_ENEMY.marks,
    selected: [6,5]
  });

  // deploy board + pencil
  renderBoard(document.getElementById('deploy-board'), DEPLOY_BOARD);
  buildAnaGrid(document.getElementById('ana-grid'));
  buildAnatomy(document.getElementById('ref-anatomy'));

  var deployScreen = document.getElementById('g-deploy');
  var pcell = document.querySelector('#deploy-board .cell[data-r="9"][data-c="3"]');
  if(deployScreen && pcell){
    var st = deployScreen.querySelector('.stage').getBoundingClientRect();
    var cr = pcell.getBoundingClientRect();
    var pencil = document.createElement('div');
    pencil.className = 'pencil-cursor';
    pencil.innerHTML = pixColorSprite(PENCIL, 3);
    pencil.style.left = Math.round(cr.right - st.left - 8) + 'px';
    pencil.style.top = Math.round(cr.bottom - st.top - 30) + 'px';
    deployScreen.querySelector('.stage').appendChild(pencil);
  }

  // lobby
  renderLobby();
  hydrateAvatarsAndIcons(document.querySelector('.lobby-screen') || document);

  // dice + palette
  renderDie(document.getElementById('die-left'), 6);
  renderDie(document.getElementById('die-right'), 3);
  renderPalette();
  renderAmmoShow();
  renderAstroShow();

  /* ============================================================
     v0.4: in-battle chat panel + dock (interactive demo only)
     ============================================================ */
  (function initBattleChat(){
    var tabs = document.getElementById('battle-tabs');
    if(!tabs) return;
    var tabBtns = tabs.querySelectorAll('.bt-tab');
    var panes = tabs.querySelectorAll('.bt-pane');
    var fold = tabs.querySelector('.bt-fold');
    var badge = tabs.querySelector('.bt-badge');
    var unread = document.getElementById('cd-unread');
    var list = document.getElementById('battle-chat-list');
    var input = document.getElementById('cd-input');
    var send = document.getElementById('cd-send');

    function show(name){
      tabs.classList.remove('collapsed');
      tabBtns.forEach(function(b){ b.classList.toggle('on', b.getAttribute('data-btab') === name); });
      panes.forEach(function(p){ p.classList.toggle('on', p.getAttribute('data-bpane') === name); });
      if(name === 'chat'){
        if(badge) badge.style.display = 'none';
        if(unread) unread.style.display = 'none';
        if(list) list.scrollTop = list.scrollHeight;
      }
    }
    tabBtns.forEach(function(b){
      b.addEventListener('click', function(){ show(b.getAttribute('data-btab')); });
    });
    if(fold){
      fold.addEventListener('click', function(){ tabs.classList.toggle('collapsed'); });
    }
    function sendNow(){
      if(!input) return;
      var v = input.value.trim();
      if(!v) return;
      var row = document.createElement('div');
      row.className = 'bcr self';
      row.innerHTML = '<span class="bav" data-avatar="mug" data-scale="2"></span><div><b>你</b>' + esc(v) + '</div>';
      hydrateAvatarsAndIcons(row);
      if(list) list.appendChild(row);
      input.value = '';
      show('chat');
      if(list) list.scrollTop = list.scrollHeight;
    }
    if(send) send.addEventListener('click', sendNow);
    if(input){
      input.addEventListener('keydown', function(e){
        if(e.key === 'Enter'){ e.preventDefault(); sendNow(); }
        else if(e.key === 'Escape'){ input.blur(); }
        e.stopPropagation();
      });
    }
    document.querySelectorAll('.cd-emotes button').forEach(function(b){
      b.addEventListener('click', function(){
        if(!input) return;
        input.value = b.textContent;
        input.focus();
      });
    });
  })();

  /* ============================================================
     Fit screens to page width (non-isolated)
     ============================================================ */
  function fitAll(){
    document.querySelectorAll('.fit').forEach(function(f){
      var w = parseInt(f.getAttribute('data-w') || '1280', 10);
      var h = parseInt(f.getAttribute('data-h') || '720', 10);
      var avail = f.clientWidth;
      var s = Math.min(1, avail / w);
      var inner = f.querySelector('.game-screen');
      if(inner) inner.style.transform = 'scale(' + s + ')';
      f.style.height = Math.round(h * s) + 'px';
    });
  }

  var params = new URLSearchParams(location.search);
  var shot = params.get('screen');

  if(shot){
    var target = document.querySelector('.shot[data-shot="' + shot + '"]');
    if(target){
      // Move the target out of the page so the screenshot contains only the mockup.
      document.body.innerHTML = '';
      target.classList.add('shot-isolated');
      document.body.appendChild(target);
      document.body.classList.add('isolate');
      if(shot === 'mobile'){
        document.body.classList.add('mobile-iso');
        document.body.style.padding = '20px';
        document.body.style.width = 'fit-content';
      }else{
        var fit = target.querySelector('.fit');
        var w = parseInt(fit.getAttribute('data-w'), 10);
        var h = parseInt(fit.getAttribute('data-h'), 10);
        fit.style.width = w + 'px';
        fit.style.height = h + 'px';
        document.body.style.width = w + 'px';
        document.body.style.height = h + 'px';
      }
    }
  }else{
    fitAll();
    window.addEventListener('resize', fitAll);
  }
})();
