#!/usr/bin/env python3
import gi, sys, json
gi.require_version('Gtk', '3.0'); gi.require_version('WebKit2', '4.1')
from gi.repository import Gtk, WebKit2, GLib
OUT = sys.argv[1]
w = Gtk.OffscreenWindow(); w.set_default_size(1440, 900)
v = WebKit2.WebView(); v.set_size_request(1440, 900); w.add(v); w.show_all()
steps = []
def js(code, then):
    def done(view, res, *_):
        try: r = view.evaluate_javascript_finish(res).to_string()
        except Exception as e: r = 'ERR ' + str(e)
        then(r)
    v.evaluate_javascript(code, -1, None, None, None, done, None)
def snap(name, then):
    try:
        pb = w.get_pixbuf(); pb.savev(f'{OUT}/{name}.png', 'png', [], [])
    except Exception as e: steps.append(f'snapshot {name} failed: {e}')
    then()
def later(ms, fn): GLib.timeout_add(ms, lambda: (fn(), False)[1])
CLICK_ROW = "(()=>{const fire=(el)=>{el.scrollIntoView({block:'center'});const r=el.getBoundingClientRect();const o={bubbles:true,cancelable:true,clientX:r.x+r.width/2,clientY:r.y+r.height/2,button:0,pointerId:1,isPrimary:true,view:window};el.dispatchEvent(new PointerEvent('pointerdown',o));el.dispatchEvent(new MouseEvent('mousedown',o));el.dispatchEvent(new PointerEvent('pointerup',o));el.dispatchEvent(new MouseEvent('mouseup',o));el.dispatchEvent(new MouseEvent('click',o));};const r=[...document.querySelectorAll('[data-testid=research-row]')].find(e=>e.textContent.includes(%s)); if(!r) return 'no row'; fire(r); return 'clicked'})()"
def s1():
    js("(()=>{const fire=(el)=>{el.scrollIntoView({block:'center'});const r=el.getBoundingClientRect();const o={bubbles:true,cancelable:true,clientX:r.x+r.width/2,clientY:r.y+r.height/2,button:0,pointerId:1,isPrimary:true,view:window};el.dispatchEvent(new PointerEvent('pointerdown',o));el.dispatchEvent(new MouseEvent('mousedown',o));el.dispatchEvent(new PointerEvent('pointerup',o));el.dispatchEvent(new MouseEvent('mouseup',o));el.dispatchEvent(new MouseEvent('click',o));};const r=document.querySelector('[data-testid=recent-item]'); if(!r) return 'no recent'; fire(r); return 'opened '+r.textContent.trim().slice(0,40)})()", lambda r: (steps.append('recent '+r), later(3000, s2)))
def s2():
    js("(()=>{const fire=(el)=>{el.scrollIntoView({block:'center'});const r=el.getBoundingClientRect();const o={bubbles:true,cancelable:true,clientX:r.x+r.width/2,clientY:r.y+r.height/2,button:0,pointerId:1,isPrimary:true,view:window};el.dispatchEvent(new PointerEvent('pointerdown',o));el.dispatchEvent(new MouseEvent('mousedown',o));el.dispatchEvent(new PointerEvent('pointerup',o));el.dispatchEvent(new MouseEvent('mouseup',o));el.dispatchEvent(new MouseEvent('click',o));};const n=[...document.querySelectorAll('[data-testid=binder-node-title]')].find(e=>e.textContent.trim()==='Lanterns on the Water'); if(!n) return 'no node'; fire(n); return 'clicked'})()", lambda r: (steps.append('open scene '+r), later(2500, s3)))
def s3():
    js("JSON.stringify([...document.querySelectorAll('.cm-rev')].map(e=>[e.dataset.round,getComputedStyle(e).color,getComputedStyle(e).textDecorationLine]).slice(0,4))", lambda r: (steps.append('rev marks '+r), snap('wk-revision', lambda: js(CLICK_ROW % json.dumps('Shiomi map'), lambda r2: (steps.append('map '+r2), later(2500, s4))))))
def s4():
    js("(()=>{const i=document.querySelector('[data-testid=research-image]'); return i? JSON.stringify({w:i.naturalWidth, src:(i.currentSrc||i.src).slice(0,30)}):'no img'})()", lambda r: (steps.append('image '+r), snap('wk-image', lambda: js(CLICK_ROW % json.dumps('Ferry timetable'), lambda r2: (steps.append('pdf '+r2), later(6000, s5))))))
def s5():
    js("(()=>{const p=document.querySelector('[data-testid=research-pdf-page][data-page=\"1\"]'); const e=document.querySelector('[data-testid=research-pdf-error]'); if(e) return 'error: '+e.textContent; if(!p) return 'no page'; const c=p.querySelector('canvas'); const g=c.getContext('2d'); const seen=new Set(); for(let i=0;i<16;i++)for(let j=0;j<16;j++) seen.add(g.getImageData(Math.floor((i+.5)*c.width/16),Math.floor((j+.5)*c.height/16),1,1).data.join()); return JSON.stringify({pages:document.querySelectorAll('[data-testid=research-pdf-page]').length, rendered:p.dataset.rendered, colours:seen.size, pageno:document.querySelector('[data-testid=research-pdf-pageno]')?.textContent})})()", lambda r: (steps.append('pdf page '+r), snap('wk-pdf', finish)))
def finish():
    print('\n'.join(steps)); Gtk.main_quit()
def loaded(view, ev):
    if ev == WebKit2.LoadEvent.FINISHED and not steps: later(4000, s1)
v.connect('load-changed', loaded)
v.load_uri('http://127.0.0.1:5173/?seed=revised')
GLib.timeout_add_seconds(90, lambda: (print('\n'.join(steps)+'\nTIMEOUT'), Gtk.main_quit()))
Gtk.main()
