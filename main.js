const {app,BrowserWindow}=require('electron');
function create(){const w=new BrowserWindow({width:720,height:720,icon:__dirname+'/icon.png',autoHideMenuBar:true});w.loadFile('index.html');}
app.whenReady().then(create);app.on('window-all-closed',()=>app.quit());
