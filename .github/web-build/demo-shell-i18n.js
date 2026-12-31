// The web demo's loading screen in the app's languages. The language is the one chosen on the
// website (same origin), else the browser's. Translations are machine-made until native review.
(function () {
  var texts = /* texts */{
 "en": {
  "downloading": "Downloading NoteCraft…",
  "opening": "Opening notebooks…",
  "welcome": "Loading the Welcome notebook…",
  "starting": "Starting the editor…",
  "fallback": "Trying another way to draw…",
  "slow": "Taking longer than expected. Check your connection and choose Retry, or keep waiting.",
  "retry": "Retry",
  "failed": "NoteCraft could not start in this browser. Try another browser or the desktop app.",
  "software": "Running without graphics acceleration, so NoteCraft may feel slow. Turn on graphics acceleration in your browser settings to speed it up.",
  "dismiss": "OK"
 },
 "ar": {
  "downloading": "جارٍ تنزيل NoteCraft…",
  "opening": "جارٍ فتح الدفاتر…",
  "welcome": "جارٍ تحميل دفتر الترحيب…",
  "starting": "جارٍ تشغيل المحرر…",
  "fallback": "جارٍ تجربة طريقة رسم أخرى…",
  "slow": "يستغرق الأمر وقتًا أطول من المتوقع. تحقق من اتصالك واختر إعادة المحاولة، أو تابع الانتظار.",
  "retry": "إعادة المحاولة",
  "failed": "تعذّر تشغيل NoteCraft في هذا المتصفح. جرّب متصفحًا آخر أو تطبيق سطح المكتب.",
  "software": "يعمل NoteCraft دون تسريع رسومي، لذا قد يبدو بطيئًا. فعّل تسريع الرسوميات في إعدادات المتصفح لتسريعه.",
  "dismiss": "موافق"
 },
 "de": {
  "downloading": "NoteCraft wird heruntergeladen…",
  "opening": "Notizbücher werden geöffnet…",
  "welcome": "Das Willkommens-Notizbuch wird geladen…",
  "starting": "Der Editor wird gestartet…",
  "fallback": "Eine andere Art der Darstellung wird versucht…",
  "slow": "Das dauert länger als erwartet. Prüfe deine Verbindung und wähle „Erneut versuchen“, oder warte weiter.",
  "retry": "Erneut versuchen",
  "failed": "NoteCraft konnte in diesem Browser nicht gestartet werden. Probiere einen anderen Browser oder die Desktop-App.",
  "software": "NoteCraft läuft ohne Grafikbeschleunigung und kann sich langsam anfühlen. Aktiviere die Grafikbeschleunigung in den Browsereinstellungen, um es zu beschleunigen.",
  "dismiss": "OK"
 },
 "es": {
  "downloading": "Descargando NoteCraft…",
  "opening": "Abriendo cuadernos…",
  "welcome": "Cargando el cuaderno de bienvenida…",
  "starting": "Iniciando el editor…",
  "fallback": "Probando otra forma de dibujar…",
  "slow": "Está tardando más de lo esperado. Comprueba tu conexión y elige Reintentar, o sigue esperando.",
  "retry": "Reintentar",
  "failed": "NoteCraft no pudo iniciarse en este navegador. Prueba otro navegador o la aplicación de escritorio.",
  "software": "Se ejecuta sin aceleración gráfica, así que NoteCraft puede ir lento. Activa la aceleración gráfica en los ajustes del navegador para que vaya más rápido.",
  "dismiss": "Aceptar"
 },
 "fa": {
  "downloading": "در حال دانلود NoteCraft…",
  "opening": "در حال باز کردن دفترها…",
  "welcome": "در حال بارگذاری دفتر خوشامدگویی…",
  "starting": "در حال راه‌اندازی ویرایشگر…",
  "fallback": "در حال امتحان روش دیگری برای نمایش…",
  "slow": "بیش از حد انتظار طول کشیده است. اتصال خود را بررسی کنید و «تلاش دوباره» را بزنید، یا همچنان منتظر بمانید.",
  "retry": "تلاش دوباره",
  "failed": "NoteCraft در این مرورگر راه‌اندازی نشد. مرورگر دیگری یا برنامه دسکتاپ را امتحان کنید.",
  "software": "بدون شتاب‌دهی گرافیکی اجرا می‌شود، بنابراین ممکن است NoteCraft کند باشد. برای سرعت بیشتر، شتاب‌دهی گرافیکی را در تنظیمات مرورگر روشن کنید.",
  "dismiss": "تأیید"
 },
 "fi": {
  "downloading": "Ladataan NoteCraftia…",
  "opening": "Avataan muistikirjoja…",
  "welcome": "Ladataan Tervetuloa-muistikirjaa…",
  "starting": "Käynnistetään editoria…",
  "fallback": "Kokeillaan toista piirtotapaa…",
  "slow": "Tämä kestää odotettua kauemmin. Tarkista yhteys ja valitse Yritä uudelleen, tai jatka odottamista.",
  "retry": "Yritä uudelleen",
  "failed": "NoteCraftia ei voitu käynnistää tässä selaimessa. Kokeile toista selainta tai työpöytäsovellusta.",
  "software": "Käytössä ei ole grafiikkakiihdytystä, joten NoteCraft voi tuntua hitaalta. Ota grafiikkakiihdytys käyttöön selaimen asetuksista nopeuttaaksesi sitä.",
  "dismiss": "OK"
 },
 "fr": {
  "downloading": "Téléchargement de NoteCraft…",
  "opening": "Ouverture des carnets…",
  "welcome": "Chargement du carnet de bienvenue…",
  "starting": "Démarrage de l'éditeur…",
  "fallback": "Essai d'une autre méthode d'affichage…",
  "slow": "C'est plus long que prévu. Vérifiez votre connexion et choisissez Réessayer, ou continuez d'attendre.",
  "retry": "Réessayer",
  "failed": "NoteCraft n'a pas pu démarrer dans ce navigateur. Essayez un autre navigateur ou l'application de bureau.",
  "software": "NoteCraft fonctionne sans accélération graphique et peut sembler lent. Activez l'accélération graphique dans les paramètres du navigateur pour l'accélérer.",
  "dismiss": "OK"
 },
 "he": {
  "downloading": "מוריד את NoteCraft…",
  "opening": "פותח מחברות…",
  "welcome": "טוען את מחברת הפתיחה…",
  "starting": "מפעיל את העורך…",
  "fallback": "מנסה דרך אחרת להציג…",
  "slow": "זה לוקח יותר זמן מהצפוי. בדקו את החיבור ובחרו ניסיון חוזר, או המשיכו להמתין.",
  "retry": "ניסיון חוזר",
  "failed": "לא ניתן היה להפעיל את NoteCraft בדפדפן הזה. נסו דפדפן אחר או את אפליקציית שולחן העבודה.",
  "software": "פועל ללא האצה גרפית, ולכן NoteCraft עשוי להיות איטי. הפעילו האצה גרפית בהגדרות הדפדפן כדי להאיץ אותו.",
  "dismiss": "אישור"
 },
 "hi": {
  "downloading": "NoteCraft डाउनलोड हो रहा है…",
  "opening": "नोटबुक खोली जा रही हैं…",
  "welcome": "स्वागत नोटबुक लोड हो रही है…",
  "starting": "एडिटर शुरू हो रहा है…",
  "fallback": "दिखाने का दूसरा तरीका आज़माया जा रहा है…",
  "slow": "अपेक्षा से अधिक समय लग रहा है। अपना कनेक्शन जाँचें और फिर कोशिश करें चुनें, या प्रतीक्षा करते रहें।",
  "retry": "फिर कोशिश करें",
  "failed": "इस ब्राउज़र में NoteCraft शुरू नहीं हो सका। कोई दूसरा ब्राउज़र या डेस्कटॉप ऐप आज़माएँ।",
  "software": "ग्राफ़िक्स त्वरण के बिना चल रहा है, इसलिए NoteCraft धीमा लग सकता है। तेज़ करने के लिए ब्राउज़र सेटिंग में ग्राफ़िक्स त्वरण चालू करें।",
  "dismiss": "ठीक है"
 },
 "hu": {
  "downloading": "A NoteCraft letöltése…",
  "opening": "Jegyzetfüzetek megnyitása…",
  "welcome": "Az üdvözlő jegyzetfüzet betöltése…",
  "starting": "A szerkesztő indítása…",
  "fallback": "Másik megjelenítési mód kipróbálása…",
  "slow": "A vártnál tovább tart. Ellenőrizd a kapcsolatot, és válaszd az Újra lehetőséget, vagy várj tovább.",
  "retry": "Újra",
  "failed": "A NoteCraft nem tudott elindulni ebben a böngészőben. Próbálj ki egy másik böngészőt vagy az asztali alkalmazást.",
  "software": "Grafikus gyorsítás nélkül fut, ezért a NoteCraft lassúnak tűnhet. A gyorsításhoz kapcsold be a grafikus gyorsítást a böngésző beállításaiban.",
  "dismiss": "OK"
 },
 "it": {
  "downloading": "Download di NoteCraft…",
  "opening": "Apertura dei blocchi note…",
  "welcome": "Caricamento del blocco note di benvenuto…",
  "starting": "Avvio dell'editor…",
  "fallback": "Provo un altro modo di disegnare…",
  "slow": "Ci sta mettendo più del previsto. Controlla la connessione e scegli Riprova, oppure continua ad aspettare.",
  "retry": "Riprova",
  "failed": "NoteCraft non è riuscito ad avviarsi in questo browser. Prova un altro browser o l'app desktop.",
  "software": "In esecuzione senza accelerazione grafica, quindi NoteCraft può risultare lento. Attiva l'accelerazione grafica nelle impostazioni del browser per velocizzarlo.",
  "dismiss": "OK"
 },
 "ja": {
  "downloading": "NoteCraft をダウンロードしています…",
  "opening": "ノートブックを開いています…",
  "welcome": "ウェルカムノートブックを読み込んでいます…",
  "starting": "エディターを起動しています…",
  "fallback": "別の描画方法を試しています…",
  "slow": "予想より時間がかかっています。接続を確認して「再試行」を選ぶか、そのままお待ちください。",
  "retry": "再試行",
  "failed": "このブラウザーでは NoteCraft を起動できませんでした。別のブラウザーかデスクトップ版をお試しください。",
  "software": "グラフィックアクセラレーションなしで動作しているため、動きが遅く感じることがあります。ブラウザーの設定でグラフィックアクセラレーションを有効にすると速くなります。",
  "dismiss": "OK"
 },
 "ka": {
  "downloading": "NoteCraft იტვირთება…",
  "opening": "რვეულები იხსნება…",
  "welcome": "მისასალმებელი რვეული იტვირთება…",
  "starting": "რედაქტორი იშვება…",
  "fallback": "იცდება ხატვის სხვა გზა…",
  "slow": "მოსალოდნელზე მეტი დრო სჭირდება. შეამოწმეთ კავშირი და აირჩიეთ ხელახლა ცდა, ან განაგრძეთ ლოდინი.",
  "retry": "ხელახლა ცდა",
  "failed": "NoteCraft ამ ბრაუზერში ვერ გაეშვა. სცადეთ სხვა ბრაუზერი ან დესკტოპის აპლიკაცია.",
  "software": "მუშაობს გრაფიკული აჩქარების გარეშე, ამიტომ NoteCraft შეიძლება ნელი იყოს. დასაჩქარებლად ჩართეთ გრაფიკული აჩქარება ბრაუზერის პარამეტრებში.",
  "dismiss": "OK"
 },
 "ko": {
  "downloading": "NoteCraft를 다운로드하는 중…",
  "opening": "노트북을 여는 중…",
  "welcome": "시작 노트북을 불러오는 중…",
  "starting": "편집기를 시작하는 중…",
  "fallback": "다른 그리기 방식을 시도하는 중…",
  "slow": "예상보다 오래 걸립니다. 연결을 확인하고 다시 시도를 선택하거나 계속 기다려 주세요.",
  "retry": "다시 시도",
  "failed": "이 브라우저에서 NoteCraft를 시작할 수 없습니다. 다른 브라우저나 데스크톱 앱을 사용해 보세요.",
  "software": "그래픽 가속 없이 실행 중이라 느리게 느껴질 수 있습니다. 브라우저 설정에서 그래픽 가속을 켜면 더 빨라집니다.",
  "dismiss": "확인"
 },
 "nl": {
  "downloading": "NoteCraft wordt gedownload…",
  "opening": "Notitieboeken worden geopend…",
  "welcome": "Het welkomstnotitieboek wordt geladen…",
  "starting": "De editor wordt gestart…",
  "fallback": "Een andere manier van tekenen proberen…",
  "slow": "Dit duurt langer dan verwacht. Controleer je verbinding en kies Opnieuw proberen, of wacht nog even.",
  "retry": "Opnieuw proberen",
  "failed": "NoteCraft kon niet starten in deze browser. Probeer een andere browser of de desktop-app.",
  "software": "NoteCraft draait zonder grafische versnelling en kan traag aanvoelen. Zet grafische versnelling aan in je browserinstellingen om het sneller te maken.",
  "dismiss": "OK"
 },
 "pl": {
  "downloading": "Pobieranie NoteCraft…",
  "opening": "Otwieranie notesów…",
  "welcome": "Wczytywanie notesu powitalnego…",
  "starting": "Uruchamianie edytora…",
  "fallback": "Próba innego sposobu rysowania…",
  "slow": "Trwa to dłużej niż zwykle. Sprawdź połączenie i wybierz Spróbuj ponownie albo poczekaj.",
  "retry": "Spróbuj ponownie",
  "failed": "Nie udało się uruchomić NoteCraft w tej przeglądarce. Spróbuj innej przeglądarki lub aplikacji na komputer.",
  "software": "Działa bez przyspieszenia graficznego, więc NoteCraft może być wolny. Włącz przyspieszenie graficzne w ustawieniach przeglądarki, aby przyspieszyć działanie.",
  "dismiss": "OK"
 },
 "pt-BR": {
  "downloading": "Baixando o NoteCraft…",
  "opening": "Abrindo cadernos…",
  "welcome": "Carregando o caderno de boas-vindas…",
  "starting": "Iniciando o editor…",
  "fallback": "Tentando outra forma de desenhar…",
  "slow": "Está demorando mais que o esperado. Verifique sua conexão e escolha Tentar novamente, ou continue aguardando.",
  "retry": "Tentar novamente",
  "failed": "O NoteCraft não conseguiu iniciar neste navegador. Tente outro navegador ou o app para computador.",
  "software": "Executando sem aceleração gráfica, então o NoteCraft pode ficar lento. Ative a aceleração gráfica nas configurações do navegador para deixá-lo mais rápido.",
  "dismiss": "OK"
 },
 "ru": {
  "downloading": "Загрузка NoteCraft…",
  "opening": "Открываются блокноты…",
  "welcome": "Загружается приветственный блокнот…",
  "starting": "Запускается редактор…",
  "fallback": "Пробуем другой способ отрисовки…",
  "slow": "Это занимает больше времени, чем ожидалось. Проверьте подключение и нажмите «Повторить» или подождите ещё.",
  "retry": "Повторить",
  "failed": "Не удалось запустить NoteCraft в этом браузере. Попробуйте другой браузер или приложение для компьютера.",
  "software": "NoteCraft работает без аппаратного ускорения и может казаться медленным. Включите аппаратное ускорение в настройках браузера, чтобы ускорить его.",
  "dismiss": "ОК"
 },
 "sv": {
  "downloading": "Laddar ner NoteCraft…",
  "opening": "Öppnar anteckningsböcker…",
  "welcome": "Läser in välkomstanteckningsboken…",
  "starting": "Startar redigeraren…",
  "fallback": "Provar ett annat sätt att rita…",
  "slow": "Det tar längre tid än väntat. Kontrollera anslutningen och välj Försök igen, eller fortsätt vänta.",
  "retry": "Försök igen",
  "failed": "NoteCraft kunde inte starta i den här webbläsaren. Prova en annan webbläsare eller skrivbordsappen.",
  "software": "Körs utan grafikacceleration, så NoteCraft kan kännas långsamt. Slå på grafikacceleration i webbläsarens inställningar för att göra det snabbare.",
  "dismiss": "OK"
 },
 "tr": {
  "downloading": "NoteCraft indiriliyor…",
  "opening": "Defterler açılıyor…",
  "welcome": "Hoş Geldiniz defteri yükleniyor…",
  "starting": "Düzenleyici başlatılıyor…",
  "fallback": "Başka bir çizim yöntemi deneniyor…",
  "slow": "Beklenenden uzun sürüyor. Bağlantınızı kontrol edip Yeniden dene'yi seçin veya beklemeye devam edin.",
  "retry": "Yeniden dene",
  "failed": "NoteCraft bu tarayıcıda başlatılamadı. Başka bir tarayıcı veya masaüstü uygulamasını deneyin.",
  "software": "Grafik hızlandırma olmadan çalışıyor, bu yüzden NoteCraft yavaş olabilir. Hızlandırmak için tarayıcı ayarlarından grafik hızlandırmayı açın.",
  "dismiss": "Tamam"
 },
 "uk": {
  "downloading": "Завантаження NoteCraft…",
  "opening": "Відкриваються блокноти…",
  "welcome": "Завантажується вітальний блокнот…",
  "starting": "Запускається редактор…",
  "fallback": "Пробуємо інший спосіб відображення…",
  "slow": "Це триває довше, ніж очікувалося. Перевірте з'єднання й натисніть «Повторити» або зачекайте ще.",
  "retry": "Повторити",
  "failed": "Не вдалося запустити NoteCraft у цьому браузері. Спробуйте інший браузер або застосунок для комп'ютера.",
  "software": "NoteCraft працює без апаратного прискорення й може бути повільним. Увімкніть апаратне прискорення в налаштуваннях браузера, щоб пришвидшити його.",
  "dismiss": "OK"
 },
 "ur": {
  "downloading": "NoteCraft ڈاؤن لوڈ ہو رہا ہے…",
  "opening": "نوٹ بکس کھولی جا رہی ہیں…",
  "welcome": "خوش آمدید نوٹ بک لوڈ ہو رہی ہے…",
  "starting": "ایڈیٹر شروع ہو رہا ہے…",
  "fallback": "دکھانے کا دوسرا طریقہ آزمایا جا رہا ہے…",
  "slow": "توقع سے زیادہ وقت لگ رہا ہے۔ اپنا کنکشن چیک کریں اور دوبارہ کوشش کریں کو منتخب کریں، یا انتظار جاری رکھیں۔",
  "retry": "دوبارہ کوشش کریں",
  "failed": "NoteCraft اس براؤزر میں شروع نہیں ہو سکا۔ کوئی دوسرا براؤزر یا ڈیسک ٹاپ ایپ آزمائیں۔",
  "software": "گرافکس ایکسلریشن کے بغیر چل رہا ہے، اس لیے NoteCraft سست محسوس ہو سکتا ہے۔ تیز کرنے کے لیے براؤزر کی ترتیبات میں گرافکس ایکسلریشن آن کریں۔",
  "dismiss": "ٹھیک ہے"
 },
 "zh": {
  "downloading": "正在下载 NoteCraft…",
  "opening": "正在打开笔记本…",
  "welcome": "正在加载欢迎笔记本…",
  "starting": "正在启动编辑器…",
  "fallback": "正在尝试其他绘制方式…",
  "slow": "所需时间比预期长。请检查网络连接并选择“重试”，或继续等待。",
  "retry": "重试",
  "failed": "NoteCraft 无法在此浏览器中启动。请尝试其他浏览器或桌面应用。",
  "software": "当前未使用图形加速，NoteCraft 可能较慢。在浏览器设置中开启图形加速可提高速度。",
  "dismiss": "确定"
 }
}/* end texts */;
  function pick(tags) {
    for (var i = 0; i < tags.length; i++) {
      var tag = String(tags[i] || "");
      if (tag === "pt" || tag.indexOf("pt-") === 0) return "pt-BR";
      var base = tag.split("-")[0].toLowerCase();
      if (texts[base]) return base;
    }
    return "en";
  }
  var saved = null;
  try { saved = localStorage.getItem("notecraft-language"); } catch (e) {}
  var code = pick([saved].concat(navigator.languages || [navigator.language]));
  window.notecraftText = function (key) { return texts[code][key] || texts.en[key] || key; };
  ["notecraft_loading", "notecraft_software"].forEach(function (id) {
    var box = document.getElementById(id);
    box.lang = code;
    box.dir = ["ar", "fa", "he", "ur"].indexOf(code) !== -1 ? "rtl" : "ltr";
  });
  document.getElementById("notecraft_stage").textContent = window.notecraftText("downloading");
  document.getElementById("notecraft_retry").textContent = window.notecraftText("retry");
  Array.prototype.forEach.call(document.querySelectorAll("[data-shell]"), function (element) {
    element.textContent = window.notecraftText(element.getAttribute("data-shell"));
  });
})();
